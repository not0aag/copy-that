//! Second-order IIR sections.

use std::f64::consts::PI;

/// A second-order section in transposed direct form II, which keeps rounding
/// noise low with only two state variables.
#[derive(Debug, Clone)]
pub struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Biquad {
    /// Band-pass with 0 dB gain at `center_hz` and roughly `bandwidth_hz`
    /// between the -3 dB points (RBJ Audio EQ Cookbook, "BPF, constant 0 dB
    /// peak gain", Q form).
    ///
    /// The bilinear transform squeezes the band a little, more so as the
    /// centre nears fs/2: at 700 Hz in 8 kHz the edges come out near -3.2 dB
    /// instead of -3.0. Nothing downstream depends on the exact edge.
    ///
    /// Used as the cheap front filter on keyed-tone modes: a 100 Hz wide
    /// band-pass ahead of a Morse detector removes most of the noise in a
    /// 2500 Hz receiver passband.
    pub fn bandpass(sample_rate: f64, center_hz: f64, bandwidth_hz: f64) -> Self {
        let w0 = 2.0 * PI * center_hz / sample_rate;
        let q = center_hz / bandwidth_hz;
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        Biquad {
            b: [alpha / a0, 0.0, -alpha / a0],
            a: [-2.0 * w0.cos() / a0, (1.0 - alpha) / a0],
            z: [0.0; 2],
        }
    }

    /// Filters one sample.
    pub fn process(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }

    /// Magnitude response at `freq_hz`, linear.
    pub fn gain_at(&self, sample_rate: f64, freq_hz: f64) -> f64 {
        let w = 2.0 * PI * freq_hz / sample_rate;
        let num = |c: [f64; 3]| {
            let re = c[0] + c[1] * w.cos() + c[2] * (2.0 * w).cos();
            let im = -c[1] * w.sin() - c[2] * (2.0 * w).sin();
            (re * re + im * im).sqrt()
        };
        num(self.b) / num([1.0, self.a[0], self.a[1]])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db(x: f64) -> f64 {
        20.0 * x.log10()
    }

    #[test]
    fn peak_is_zero_db_and_band_edges_are_near_minus_three() {
        let fs = 8000.0;
        let bp = Biquad::bandpass(fs, 700.0, 100.0);
        assert!(db(bp.gain_at(fs, 700.0)).abs() < 1e-9);
        // Edges are geometric around the centre: f0 * (sqrt(1 + 1/(4Q²)) ± 1/(2Q)).
        let q: f64 = 7.0;
        let k = (1.0 + 1.0 / (4.0 * q * q)).sqrt();
        for edge in [700.0 * (k - 1.0 / (2.0 * q)), 700.0 * (k + 1.0 / (2.0 * q))] {
            let g = db(bp.gain_at(fs, edge));
            // -3.01 dB for the analog prototype; warping costs about 0.2 dB here.
            assert!((-3.4..-3.0).contains(&g), "{edge} Hz: {g} dB");
        }
    }

    #[test]
    fn running_a_tone_through_it_matches_the_formula() {
        let fs = 8000.0;
        let mut bp = Biquad::bandpass(fs, 1000.0, 200.0);
        let f = 1150.0;
        let n = 16000;
        let out: Vec<f64> = (0..n)
            .map(|i| bp.process((2.0 * PI * f * i as f64 / fs).sin()))
            .collect();
        // Skip the start-up transient, then compare RMS with the response.
        let tail = &out[n / 2..];
        let rms = (tail.iter().map(|y| y * y).sum::<f64>() / tail.len() as f64).sqrt();
        let want = bp.gain_at(fs, f) / 2f64.sqrt();
        assert!((rms - want).abs() < 1e-3, "{rms} vs {want}");
    }
}
