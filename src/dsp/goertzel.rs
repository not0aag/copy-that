//! Single-frequency energy detection.

use std::f64::consts::PI;

/// Measures how much of one frequency is in a block of samples.
///
/// The Goertzel recurrence gives the same number as one bin of a DFT at a
/// fraction of the cost, and unlike an FFT the frequency need not sit on a bin
/// centre. That matters for Morse and FSK tones, which are wherever the
/// operator tuned them.
#[derive(Debug, Clone)]
pub struct Goertzel {
    coeff: f64,
    cos_w: f64,
    sin_w: f64,
    s1: f64,
    s2: f64,
    count: usize,
}

impl Goertzel {
    /// Detector for `freq_hz` at `sample_rate`.
    pub fn new(sample_rate: f64, freq_hz: f64) -> Self {
        let w = 2.0 * PI * freq_hz / sample_rate;
        Goertzel {
            coeff: 2.0 * w.cos(),
            cos_w: w.cos(),
            sin_w: w.sin(),
            s1: 0.0,
            s2: 0.0,
            count: 0,
        }
    }

    /// Feeds one sample.
    pub fn push(&mut self, x: f64) {
        let s0 = x + self.coeff * self.s1 - self.s2;
        self.s2 = self.s1;
        self.s1 = s0;
        self.count += 1;
    }

    /// Squared magnitude of the DFT term at the detector's frequency over the
    /// samples pushed since the last reset, divided by the block length squared
    /// so that a unit-amplitude tone reads 0.25 whatever the block size.
    pub fn power(&self) -> f64 {
        if self.count == 0 {
            return 0.0;
        }
        let re = self.s1 - self.s2 * self.cos_w;
        let im = self.s2 * self.sin_w;
        (re * re + im * im) / (self.count as f64).powi(2)
    }

    /// Starts a new block.
    pub fn reset(&mut self) {
        self.s1 = 0.0;
        self.s2 = 0.0;
        self.count = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dft_power(x: &[f64], fs: f64, f: f64) -> f64 {
        let (re, im) = x.iter().enumerate().fold((0.0, 0.0), |(re, im), (n, &v)| {
            let a = 2.0 * PI * f * n as f64 / fs;
            (re + v * a.cos(), im - v * a.sin())
        });
        (re * re + im * im) / (x.len() as f64).powi(2)
    }

    #[test]
    fn matches_a_direct_dft_off_bin_centre() {
        let fs = 8000.0;
        let x: Vec<f64> = (0..160)
            .map(|n| (2.0 * PI * 707.3 * n as f64 / fs + 0.4).sin() + 0.1)
            .collect();
        let mut g = Goertzel::new(fs, 712.0);
        x.iter().for_each(|&v| g.push(v));
        let want = dft_power(&x, fs, 712.0);
        assert!(
            (g.power() - want).abs() < 1e-9 * want.max(1.0),
            "{} vs {want}",
            g.power()
        );
    }

    #[test]
    fn unit_tone_reads_a_quarter_at_any_block_length() {
        for n in [64, 200, 1001] {
            let mut g = Goertzel::new(8000.0, 1000.0);
            (0..n).for_each(|i| g.push((2.0 * PI * 1000.0 * i as f64 / 8000.0).cos()));
            assert!((g.power() - 0.25).abs() < 0.01, "n={n}: {}", g.power());
        }
    }

    #[test]
    fn tone_two_bins_away_is_rejected() {
        // 20 ms blocks at 8 kHz: bins are 50 Hz apart.
        let mut g = Goertzel::new(8000.0, 700.0);
        (0..160).for_each(|i| g.push((2.0 * PI * 800.0 * i as f64 / 8000.0).sin()));
        assert!(g.power() < 1e-6);
        g.reset();
        assert_eq!(g.power(), 0.0);
    }
}
