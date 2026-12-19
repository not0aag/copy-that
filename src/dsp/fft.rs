//! Radix-2 fast Fourier transform for the waterfall and the spectrum tests.
//!
//! The decoders themselves mostly work sample by sample (mixers, filters,
//! loops); the FFT is for looking at a whole passband at once.

use std::f64::consts::TAU;

/// A complex number, just enough of one for the transform.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Complex {
    /// Real part.
    pub re: f64,
    /// Imaginary part.
    pub im: f64,
}

impl Complex {
    /// Builds a complex number.
    pub const fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    /// Squared magnitude.
    pub fn norm_sqr(self) -> f64 {
        self.re * self.re + self.im * self.im
    }

    fn mul(self, o: Self) -> Self {
        Self::new(self.re * o.re - self.im * o.im, self.re * o.im + self.im * o.re)
    }
}

/// A planned transform of one size: the twiddle factors and bit-reversal
/// table are worked out once and reused for every frame.
#[derive(Debug, Clone)]
pub struct Fft {
    n: usize,
    twiddles: Vec<Complex>,
    reversed: Vec<usize>,
}

impl Fft {
    /// Plans a transform of `n` points.
    ///
    /// # Panics
    ///
    /// If `n` is not a power of two.
    pub fn new(n: usize) -> Self {
        assert!(n.is_power_of_two(), "FFT size must be a power of two, got {n}");
        let twiddles = (0..n / 2)
            .map(|k| {
                let a = -TAU * k as f64 / n as f64;
                Complex::new(a.cos(), a.sin())
            })
            .collect();
        let bits = n.trailing_zeros();
        let reversed = (0..n)
            .map(|i| {
                if bits == 0 {
                    0
                } else {
                    i.reverse_bits() >> (usize::BITS - bits)
                }
            })
            .collect();
        Self { n, twiddles, reversed }
    }

    /// Number of points.
    pub fn len(&self) -> usize {
        self.n
    }

    /// Always false; a plan has at least one point.
    pub fn is_empty(&self) -> bool {
        false
    }

    /// Forward transform in place, `X[k] = sum x[n] exp(-2 pi i k n / N)`, with
    /// no scaling.
    ///
    /// # Panics
    ///
    /// If `data` is not the planned length.
    pub fn forward(&self, data: &mut [Complex]) {
        assert_eq!(data.len(), self.n, "buffer length does not match the plan");
        for i in 0..self.n {
            let j = self.reversed[i];
            if i < j {
                data.swap(i, j);
            }
        }
        let mut size = 2;
        while size <= self.n {
            let half = size / 2;
            let step = self.n / size;
            for start in (0..self.n).step_by(size) {
                for k in 0..half {
                    let t = data[start + k + half].mul(self.twiddles[k * step]);
                    let u = data[start + k];
                    data[start + k] = Complex::new(u.re + t.re, u.im + t.im);
                    data[start + k + half] = Complex::new(u.re - t.re, u.im - t.im);
                }
            }
            size *= 2;
        }
    }

    /// Inverse transform in place, scaled by 1/N so that `inverse(forward(x))`
    /// gives `x` back.
    pub fn inverse(&self, data: &mut [Complex]) {
        for c in data.iter_mut() {
            c.im = -c.im;
        }
        self.forward(data);
        let scale = 1.0 / self.n as f64;
        for c in data.iter_mut() {
            *c = Complex::new(c.re * scale, -c.im * scale);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::noise::Rng;

    fn dft(x: &[Complex]) -> Vec<Complex> {
        let n = x.len();
        (0..n)
            .map(|k| {
                x.iter().enumerate().fold(Complex::default(), |acc, (i, v)| {
                    let a = -TAU * (k * i) as f64 / n as f64;
                    let t = v.mul(Complex::new(a.cos(), a.sin()));
                    Complex::new(acc.re + t.re, acc.im + t.im)
                })
            })
            .collect()
    }

    fn random(n: usize, seed: u64) -> Vec<Complex> {
        let mut rng = Rng::new(seed);
        (0..n)
            .map(|_| Complex::new(rng.uniform() - 0.5, rng.uniform() - 0.5))
            .collect()
    }

    #[test]
    fn matches_the_direct_dft() {
        for n in [1, 2, 4, 8, 64, 256] {
            let x = random(n, n as u64);
            let mut y = x.clone();
            Fft::new(n).forward(&mut y);
            for (a, b) in y.iter().zip(dft(&x)) {
                assert!((a.re - b.re).abs() < 1e-9 && (a.im - b.im).abs() < 1e-9, "n = {n}");
            }
        }
    }

    #[test]
    fn inverse_gives_the_input_back() {
        let x = random(1024, 7);
        let fft = Fft::new(1024);
        let mut y = x.clone();
        fft.forward(&mut y);
        fft.inverse(&mut y);
        for (a, b) in y.iter().zip(&x) {
            assert!((a.re - b.re).abs() < 1e-12 && (a.im - b.im).abs() < 1e-12);
        }
    }

    #[test]
    fn energy_is_conserved() {
        let x = random(512, 3);
        let time: f64 = x.iter().map(|c| c.norm_sqr()).sum();
        let mut y = x;
        Fft::new(512).forward(&mut y);
        let freq: f64 = y.iter().map(|c| c.norm_sqr()).sum::<f64>() / 512.0;
        assert!((time - freq).abs() < 1e-9 * time);
    }

    #[test]
    fn a_bin_centred_tone_lands_in_one_bin() {
        let n = 256;
        let mut x: Vec<Complex> = (0..n)
            .map(|i| Complex::new((TAU * 10.0 * i as f64 / n as f64).cos(), 0.0))
            .collect();
        Fft::new(n).forward(&mut x);
        for (k, c) in x.iter().enumerate() {
            let expected = if k == 10 || k == n - 10 { (n / 2) as f64 } else { 0.0 };
            assert!((c.norm_sqr().sqrt() - expected).abs() < 1e-9, "bin {k}");
        }
    }

    #[test]
    #[should_panic(expected = "power of two")]
    fn refuses_other_sizes() {
        let _ = Fft::new(48);
    }
}
