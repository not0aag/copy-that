//! Level tracking.

/// Follows the amplitude of a signal with separate attack and release times.
///
/// Fast attack catches the start of a Morse element; slow release keeps the
/// level from collapsing in the gap between elements, so a threshold set from
/// it stays put through a word.
#[derive(Debug, Clone)]
pub struct Envelope {
    attack: f64,
    release: f64,
    level: f64,
}

/// One-pole coefficient that covers 63% of a step in `seconds`.
fn coefficient(sample_rate: f64, seconds: f64) -> f64 {
    if seconds <= 0.0 {
        1.0
    } else {
        1.0 - (-1.0 / (seconds * sample_rate)).exp()
    }
}

impl Envelope {
    /// Time constants in seconds.
    pub fn new(sample_rate: f64, attack_s: f64, release_s: f64) -> Self {
        Envelope {
            attack: coefficient(sample_rate, attack_s),
            release: coefficient(sample_rate, release_s),
            level: 0.0,
        }
    }

    /// Feeds one sample (any sign) and returns the current level.
    pub fn process(&mut self, x: f64) -> f64 {
        let target = x.abs();
        let k = if target > self.level { self.attack } else { self.release };
        self.level += k * (target - self.level);
        self.level
    }

    /// Current level.
    pub fn level(&self) -> f64 {
        self.level
    }
}

/// Automatic gain control: scales the input so its envelope sits at
/// `target`.
///
/// Gain is capped so that silence (or a dead receiver) does not get amplified
/// into full-scale noise.
#[derive(Debug, Clone)]
pub struct Agc {
    envelope: Envelope,
    target: f64,
    max_gain: f64,
}

impl Agc {
    /// `max_gain` is linear (100.0 is 40 dB).
    pub fn new(sample_rate: f64, attack_s: f64, release_s: f64, target: f64, max_gain: f64) -> Self {
        Agc {
            envelope: Envelope::new(sample_rate, attack_s, release_s),
            target,
            max_gain,
        }
    }

    /// Scales one sample.
    pub fn process(&mut self, x: f64) -> f64 {
        let level = self.envelope.process(x);
        let gain = if level > 0.0 {
            (self.target / level).min(self.max_gain)
        } else {
            self.max_gain
        };
        x * gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn step_response_reaches_63_percent_in_one_time_constant() {
        let fs = 8000.0;
        let mut env = Envelope::new(fs, 0.005, 0.1);
        let n = (0.005 * fs) as usize;
        let mut level = 0.0;
        for _ in 0..n {
            level = env.process(1.0);
        }
        assert!((level - 0.632).abs() < 0.01, "{level}");
    }

    #[test]
    fn release_is_slower_than_attack() {
        let fs = 8000.0;
        let mut env = Envelope::new(fs, 0.002, 0.05);
        (0..800).for_each(|_| {
            env.process(1.0);
        });
        (0..80).for_each(|_| {
            env.process(0.0);
        }); // 10 ms of silence
        assert!(env.level() > 0.8, "{}", env.level());
    }

    #[test]
    fn agc_brings_a_quiet_tone_up_to_the_target() {
        let fs = 8000.0;
        let mut agc = Agc::new(fs, 0.01, 0.2, 0.5, 1000.0);
        let out: Vec<f64> = (0..16000)
            .map(|i| agc.process(0.01 * (2.0 * PI * 600.0 * i as f64 / fs).sin()))
            .collect();
        let peak = out[12000..].iter().fold(0.0f64, |m, y| m.max(y.abs()));
        // The envelope of a rectified sine sits a little under its peak, so the
        // output peak lands somewhat above the target.
        assert!((0.5..0.9).contains(&peak), "{peak}");
    }

    #[test]
    fn agc_gain_is_capped_on_silence() {
        let mut agc = Agc::new(8000.0, 0.01, 0.2, 0.5, 100.0);
        assert_eq!(agc.process(0.0), 0.0);
        assert!((agc.process(1e-6) - 1e-4).abs() < 1e-12);
    }
}
