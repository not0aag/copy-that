//! Finite impulse response filters designed by the window method.

use std::f64::consts::PI;

/// Low-pass taps: an ideal sinc cut to `taps` samples and shaped by a Blackman
/// window.
///
/// The Blackman window trades a wider transition band (about 5.5·fs/taps) for
/// a stopband around -74 dB, which is below the 16-bit noise floor of the
/// recordings this crate reads. Taps are normalised to unit gain at DC.
///
/// # Panics
/// If `taps` is even (an odd length keeps the delay a whole number of samples)
/// or the cutoff is not between 0 and fs/2.
pub fn lowpass(sample_rate: f64, cutoff_hz: f64, taps: usize) -> Vec<f64> {
    assert!(taps % 2 == 1, "use an odd number of taps");
    assert!(
        cutoff_hz > 0.0 && cutoff_hz < sample_rate / 2.0,
        "cutoff must be inside 0..fs/2"
    );
    let fc = cutoff_hz / sample_rate;
    let mid = (taps / 2) as f64;
    let mut h: Vec<f64> = (0..taps)
        .map(|i| {
            let n = i as f64 - mid;
            let sinc = if n == 0.0 {
                2.0 * fc
            } else {
                (2.0 * PI * fc * n).sin() / (PI * n)
            };
            let w = 0.42 - 0.5 * (2.0 * PI * i as f64 / (taps - 1) as f64).cos()
                + 0.08 * (4.0 * PI * i as f64 / (taps - 1) as f64).cos();
            sinc * w
        })
        .collect();
    let dc: f64 = h.iter().sum();
    h.iter_mut().for_each(|x| *x /= dc);
    h
}

/// Low-pass taps designed to a specification with a Kaiser window: flat to
/// `pass_hz`, at least `atten_db` down from `stop_hz` up. The length is
/// whatever the spec needs (Kaiser's estimate, rounded up to odd).
///
/// The Blackman design above fixes the stopband near -74 dB and leaves the
/// transition width to the tap count. When a strong signal sits just outside
/// the band, the transition width is what matters, and the Kaiser window
/// trades exactly as much stopband depth for it as the spec allows.
///
/// # Panics
///
/// If the band edges are not `0 < pass_hz < stop_hz < fs/2`, or `atten_db`
/// is not positive.
pub fn kaiser_lowpass(sample_rate: f64, pass_hz: f64, stop_hz: f64, atten_db: f64) -> Vec<f64> {
    assert!(
        0.0 < pass_hz && pass_hz < stop_hz && stop_hz < sample_rate / 2.0,
        "band edges must satisfy 0 < pass < stop < fs/2"
    );
    assert!(atten_db > 0.0, "attenuation must be positive");
    let beta = if atten_db > 50.0 {
        0.1102 * (atten_db - 8.7)
    } else if atten_db >= 21.0 {
        0.5842 * (atten_db - 21.0).powf(0.4) + 0.07886 * (atten_db - 21.0)
    } else {
        0.0
    };
    let width = 2.0 * PI * (stop_hz - pass_hz) / sample_rate;
    let taps = (((atten_db - 8.0) / (2.285 * width)).ceil() as usize + 1) | 1;
    let fc = 0.5 * (pass_hz + stop_hz) / sample_rate;
    let mid = (taps / 2) as f64;
    let i0_beta = bessel_i0(beta);
    let mut h: Vec<f64> = (0..taps)
        .map(|i| {
            let n = i as f64 - mid;
            let sinc = if n == 0.0 {
                2.0 * fc
            } else {
                (2.0 * PI * fc * n).sin() / (PI * n)
            };
            let r = n / mid;
            sinc * bessel_i0(beta * (1.0 - r * r).max(0.0).sqrt()) / i0_beta
        })
        .collect();
    let dc: f64 = h.iter().sum();
    h.iter_mut().for_each(|x| *x /= dc);
    h
}

/// Modified Bessel function of the first kind, order zero, by its power
/// series. Converges quickly for the arguments a Kaiser window uses (under
/// about 15).
fn bessel_i0(x: f64) -> f64 {
    let q = 0.25 * x * x;
    let (mut sum, mut term) = (1.0, 1.0);
    for k in 1..200 {
        term *= q / (k * k) as f64;
        sum += term;
        if term < 1e-16 * sum {
            break;
        }
    }
    sum
}

/// Magnitude response of `taps` at `freq_hz`, linear.
pub fn gain_at(taps: &[f64], sample_rate: f64, freq_hz: f64) -> f64 {
    let w = 2.0 * PI * freq_hz / sample_rate;
    let (re, im) = taps.iter().enumerate().fold((0.0, 0.0), |(re, im), (n, &h)| {
        (re + h * (w * n as f64).cos(), im - h * (w * n as f64).sin())
    });
    (re * re + im * im).sqrt()
}

/// A FIR filter that keeps its own history, so audio can be fed in blocks of
/// any size and the output is the same as filtering the whole signal at once.
#[derive(Debug, Clone)]
pub struct Fir {
    taps: Vec<f64>,
    // Each input is written twice, at i and i + len, so the newest `len`
    // samples are always one contiguous slice and the inner loop has no
    // wrap-around branch.
    history: Vec<f64>,
    pos: usize,
}

impl Fir {
    /// Wraps a set of taps.
    ///
    /// # Panics
    /// If `taps` is empty.
    pub fn new(taps: Vec<f64>) -> Self {
        assert!(!taps.is_empty(), "a filter needs at least one tap");
        let n = taps.len();
        Fir {
            taps,
            history: vec![0.0; 2 * n],
            pos: 0,
        }
    }

    /// Delay through the filter in samples, for linear-phase taps.
    pub fn group_delay(&self) -> usize {
        self.taps.len() / 2
    }

    /// Filters one sample.
    pub fn process(&mut self, x: f64) -> f64 {
        self.push(x);
        self.output()
    }

    /// Takes in one sample without computing an output. With [`Fir::output`]
    /// this makes a decimator: push every sample, compute only the outputs
    /// that are kept.
    pub fn push(&mut self, x: f64) {
        let n = self.taps.len();
        self.pos = if self.pos == 0 { n - 1 } else { self.pos - 1 };
        self.history[self.pos] = x;
        self.history[self.pos + n] = x;
    }

    /// The output for the samples pushed so far.
    pub fn output(&self) -> f64 {
        let n = self.taps.len();
        let window = &self.history[self.pos..self.pos + n];
        window.iter().zip(&self.taps).map(|(a, b)| a * b).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db(x: f64) -> f64 {
        20.0 * x.log10()
    }

    #[test]
    fn passband_is_flat_and_stopband_is_below_70_db() {
        let fs = 8000.0;
        let taps = lowpass(fs, 1000.0, 101);
        // Transition is roughly 5.5 * 8000 / 101 = 436 Hz wide, centred on the cutoff.
        for f in [0.0, 200.0, 500.0, 700.0] {
            assert!(
                db(gain_at(&taps, fs, f)).abs() < 0.05,
                "{f} Hz: {} dB",
                db(gain_at(&taps, fs, f))
            );
        }
        let worst = (1300..4000)
            .step_by(5)
            .map(|f| db(gain_at(&taps, fs, f as f64)))
            .fold(f64::MIN, f64::max);
        assert!(worst < -70.0, "stopband peak {worst} dB");
    }

    #[test]
    fn cutoff_is_the_half_amplitude_point() {
        let taps = lowpass(48000.0, 3000.0, 255);
        assert!((gain_at(&taps, 48000.0, 3000.0) - 0.5).abs() < 0.01);
    }

    #[test]
    fn taps_are_symmetric() {
        let taps = lowpass(8000.0, 500.0, 63);
        for i in 0..taps.len() {
            assert!((taps[i] - taps[taps.len() - 1 - i]).abs() < 1e-15);
        }
    }

    #[test]
    fn impulse_response_is_the_taps() {
        let taps = vec![0.5, -0.25, 0.125, 1.0];
        let mut f = Fir::new(taps.clone());
        let out: Vec<f64> = (0..6).map(|i| f.process(if i == 0 { 1.0 } else { 0.0 })).collect();
        assert_eq!(&out[..4], &taps[..]);
        assert_eq!(&out[4..], &[0.0, 0.0]);
    }

    #[test]
    fn block_size_does_not_change_the_output() {
        let taps = lowpass(8000.0, 900.0, 31);
        let input: Vec<f64> = (0..500).map(|i| ((i * 7919) % 101) as f64 / 50.0 - 1.0).collect();
        let mut whole = Fir::new(taps.clone());
        let a: Vec<f64> = input.iter().map(|&x| whole.process(x)).collect();
        let mut pieces = Fir::new(taps);
        let mut b = Vec::new();
        for block in input.chunks(37) {
            b.extend(block.iter().map(|&x| pieces.process(x)));
        }
        assert_eq!(a, b);
    }

    #[test]
    fn kaiser_design_meets_its_spec() {
        let fs = 8000.0;
        for (pass, stop, atten) in [(60.0, 130.0, 60.0), (100.0, 150.0, 80.0), (1000.0, 1400.0, 40.0)] {
            let h = kaiser_lowpass(fs, pass, stop, atten);
            assert!(h.len() % 2 == 1);
            for k in 0..=20 {
                let f = pass * k as f64 / 20.0;
                assert!(db(gain_at(&h, fs, f)).abs() < 0.1, "{pass}/{stop}: {f} Hz");
            }
            let mut f = stop;
            while f < fs / 2.0 {
                let g = db(gain_at(&h, fs, f));
                assert!(g < -atten + 0.5, "{pass}/{stop}/{atten}: {g:.1} dB at {f} Hz");
                f += 3.7;
            }
        }
    }

    #[test]
    fn bessel_i0_matches_known_values() {
        assert_eq!(bessel_i0(0.0), 1.0);
        assert!((bessel_i0(1.0) - 1.266_065_877_752_008_4).abs() < 1e-14);
        assert!((bessel_i0(5.0) - 27.239_871_823_604_45).abs() < 1e-10);
    }

    #[test]
    fn push_and_output_match_process() {
        let taps = lowpass(8000.0, 500.0, 31);
        let mut a = Fir::new(taps.clone());
        let mut b = Fir::new(taps);
        for n in 0..200 {
            let x = ((n * 37) % 11) as f64 - 5.0;
            b.push(x);
            assert_eq!(a.process(x), b.output());
        }
    }
}
