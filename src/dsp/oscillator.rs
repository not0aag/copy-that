//! Numerically controlled oscillator.

use std::f64::consts::TAU;

/// A sine/cosine source whose frequency can change without a phase jump.
///
/// Phase is kept in turns (0..1) as `f64`, so after an hour at 48 kHz the
/// accumulated rounding is still far below a microradian. Keeping it in
/// radians as `f32` drifts audibly within minutes.
#[derive(Debug, Clone)]
pub struct Oscillator {
    sample_rate: f64,
    turns: f64,
    step: f64,
}

impl Oscillator {
    /// Starts at phase zero.
    ///
    /// # Panics
    /// If `sample_rate` is not positive.
    pub fn new(sample_rate: f64, frequency: f64) -> Self {
        assert!(sample_rate > 0.0, "sample rate must be positive");
        Oscillator {
            sample_rate,
            turns: 0.0,
            step: frequency / sample_rate,
        }
    }

    /// Changes frequency from the next sample on. The phase carries over, so
    /// the waveform stays continuous: this is what keeps FSK and Morse
    /// keying from splattering clicks across the band.
    pub fn set_frequency(&mut self, frequency: f64) {
        self.step = frequency / self.sample_rate;
    }

    /// Current frequency in hertz.
    pub fn frequency(&self) -> f64 {
        self.step * self.sample_rate
    }

    /// Current phase in radians, 0..2π.
    pub fn phase(&self) -> f64 {
        self.turns * TAU
    }

    /// Adds `radians` to the phase. Used by phase modulators and by loops that
    /// steer the oscillator onto a received carrier.
    pub fn shift_phase(&mut self, radians: f64) {
        self.turns = (self.turns + radians / TAU).rem_euclid(1.0);
    }

    /// Returns (cos, sin) of the current phase, then advances one sample.
    pub fn next_iq(&mut self) -> (f64, f64) {
        let (s, c) = (self.turns * TAU).sin_cos();
        self.turns = (self.turns + self.step).rem_euclid(1.0);
        (c, s)
    }

    /// Returns sin of the current phase, then advances one sample.
    pub fn next_sample(&mut self) -> f32 {
        self.next_iq().1 as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_cycle_of_a_quarter_rate_tone_is_four_samples() {
        let mut osc = Oscillator::new(8000.0, 2000.0);
        let got: Vec<f32> = (0..5).map(|_| osc.next_sample()).collect();
        let want = [0.0, 1.0, 0.0, -1.0, 0.0];
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 1e-6, "{got:?}");
        }
    }

    #[test]
    fn frequency_change_has_no_phase_jump() {
        // The largest step between samples of a unit sine at f is about
        // 2*pi*f/fs. A phase jump would show up as a much larger step.
        let fs = 8000.0;
        let mut osc = Oscillator::new(fs, 1275.0);
        let mut prev = osc.next_sample();
        for i in 0..4000 {
            if i % 37 == 0 {
                osc.set_frequency(if osc.frequency() < 1300.0 { 1445.0 } else { 1275.0 });
            }
            let s = osc.next_sample();
            let limit = (TAU * 1445.0 / fs) as f32 + 1e-4;
            assert!((s - prev).abs() <= limit, "jump of {} at sample {i}", (s - prev).abs());
            prev = s;
        }
    }

    #[test]
    fn phase_stays_accurate_over_an_hour_of_samples() {
        let fs = 48000.0;
        let f = 1000.0 + 1.0 / 3.0; // not a divisor of the rate
        let mut osc = Oscillator::new(fs, f);
        let n = 3600 * 48000u64;
        for _ in 0..n {
            osc.turns = (osc.turns + osc.step).rem_euclid(1.0);
        }
        let exact = (n as f64 * f / fs).fract() * TAU;
        let diff = (osc.phase() - exact).rem_euclid(TAU);
        let err = diff.min(TAU - diff);
        assert!(err < 1e-5, "phase error after one hour: {err} rad");
    }

    #[test]
    fn shift_phase_wraps() {
        let mut osc = Oscillator::new(8000.0, 0.0);
        osc.shift_phase(-std::f64::consts::FRAC_PI_2);
        assert!((osc.phase() - 1.5 * std::f64::consts::PI).abs() < 1e-12);
    }
}
