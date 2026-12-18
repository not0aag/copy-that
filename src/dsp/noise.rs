//! Seeded noise for building test signals.
//!
//! Every error-rate figure in this project comes from signals with noise added
//! here, so the generator is seeded and portable: the same seed gives the same
//! samples on every platform, and a failing test can be replayed exactly.

/// xoshiro256** (Blackman and Vigna, 2018), seeded through SplitMix64 as its
/// authors recommend.
#[derive(Debug, Clone)]
pub struct Rng {
    s: [u64; 4],
}

impl Rng {
    /// Seeds the generator. Any seed is fine, including 0.
    pub fn new(seed: u64) -> Self {
        let mut x = seed;
        let mut split = || {
            x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = x;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        Rng {
            s: [split(), split(), split(), split()],
        }
    }

    /// Next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        let result = self.s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = self.s[1] << 17;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(45);
        result
    }

    /// Uniform in [0, 1), from the top 53 bits.
    pub fn uniform(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    /// Standard normal sample (mean 0, variance 1), by the polar Box-Muller
    /// method. The second value of each pair is kept for the next call.
    pub fn gaussian(&mut self, spare: &mut Option<f64>) -> f64 {
        if let Some(z) = spare.take() {
            return z;
        }
        loop {
            let u = 2.0 * self.uniform() - 1.0;
            let v = 2.0 * self.uniform() - 1.0;
            let s = u * u + v * v;
            if s > 0.0 && s < 1.0 {
                let k = (-2.0 * s.ln() / s).sqrt();
                *spare = Some(v * k);
                return u * k;
            }
        }
    }
}

/// White Gaussian noise source.
#[derive(Debug, Clone)]
pub struct WhiteNoise {
    rng: Rng,
    spare: Option<f64>,
    sigma: f64,
}

impl WhiteNoise {
    /// Noise with standard deviation `sigma` (so power `sigma²`).
    pub fn new(seed: u64, sigma: f64) -> Self {
        WhiteNoise {
            rng: Rng::new(seed),
            spare: None,
            sigma,
        }
    }

    /// Next noise sample.
    pub fn next_sample(&mut self) -> f64 {
        self.sigma * self.rng.gaussian(&mut self.spare)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_output_matches_the_reference_implementation() {
        // State taken from the C reference (xoshiro256starstar.c) seeded
        // directly, so this checks the update step and output function.
        let mut r = Rng { s: [1, 2, 3, 4] };
        assert_eq!(r.next_u64(), 11520);
        assert_eq!(r.next_u64(), 0);
        assert_eq!(r.next_u64(), 1509978240);
        assert_eq!(r.next_u64(), 1215971899390074240);
    }

    #[test]
    fn same_seed_same_stream() {
        let a: Vec<u64> = {
            let mut r = Rng::new(7);
            (0..8).map(|_| r.next_u64()).collect()
        };
        let mut r = Rng::new(7);
        assert!(a.iter().all(|&x| x == r.next_u64()));
        assert_ne!(Rng::new(8).next_u64(), a[0]);
    }

    #[test]
    fn gaussian_has_unit_variance_and_zero_mean() {
        let mut noise = WhiteNoise::new(42, 1.0);
        let n = 200_000;
        let xs: Vec<f64> = (0..n).map(|_| noise.next_sample()).collect();
        let mean = xs.iter().sum::<f64>() / n as f64;
        let var = xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n as f64;
        // Standard errors: mean 1/sqrt(n) = 0.0022, variance sqrt(2/n) = 0.0032.
        assert!(mean.abs() < 0.01, "mean {mean}");
        assert!((var - 1.0).abs() < 0.015, "variance {var}");
        let tail = xs.iter().filter(|x| x.abs() > 3.0).count() as f64 / n as f64;
        assert!((tail - 0.0027).abs() < 0.0006, "beyond 3 sigma: {tail}");
    }
}
