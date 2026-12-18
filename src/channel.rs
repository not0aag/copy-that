//! Things that happen to a signal between transmitter and decoder.
//!
//! Only additive noise so far. Drift and fading come later; they live here so a
//! test can stack them in the order a real path applies them.

use crate::dsp::noise::WhiteNoise;

/// Bandwidth that signal-to-noise ratios are quoted in, in hertz.
///
/// Amateur digital-mode software (WSJT-X, fldigi's SNR readout) quotes SNR
/// against the noise in a 2500 Hz receiver passband, so a figure from this
/// crate can be compared with theirs directly. A narrowband mode can decode at
/// a negative SNR in this convention because its own filter is far narrower
/// than 2500 Hz.
pub const REFERENCE_BANDWIDTH_HZ: f64 = 2500.0;

/// Mean power (mean square) of a block of samples.
pub fn power(samples: &[f32]) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    samples.iter().map(|&s| (s as f64) * (s as f64)).sum::<f64>() / samples.len() as f64
}

/// Standard deviation of white noise that gives `snr_db` against a signal of
/// mean power `signal_power`, measured in `bandwidth_hz`.
///
/// White noise of variance σ² spreads evenly over 0..fs/2, so the share that
/// falls in the reference bandwidth is σ²·B/(fs/2).
pub fn noise_sigma(signal_power: f64, snr_db: f64, sample_rate: f64, bandwidth_hz: f64) -> f64 {
    let noise_in_band = signal_power / 10f64.powf(snr_db / 10.0);
    (noise_in_band * (sample_rate / 2.0) / bandwidth_hz).sqrt()
}

/// Adds white Gaussian noise for the given SNR in
/// [`REFERENCE_BANDWIDTH_HZ`], with signal power measured over the whole
/// block. For keyed modes (Morse, Hell) that power includes the gaps, which
/// is how a receiver's meter would see it too.
pub fn add_noise(samples: &mut [f32], sample_rate: f64, snr_db: f64, seed: u64) {
    let sigma = noise_sigma(power(samples), snr_db, sample_rate, REFERENCE_BANDWIDTH_HZ);
    let mut noise = WhiteNoise::new(seed, sigma);
    for s in samples {
        *s += noise.next_sample() as f32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::oscillator::Oscillator;

    #[test]
    fn full_band_reference_gives_the_plain_power_ratio() {
        let fs = 8000.0;
        let mut osc = Oscillator::new(fs, 1000.0);
        let clean: Vec<f32> = (0..80_000).map(|_| 0.5 * osc.next_sample()).collect();
        let sigma = noise_sigma(power(&clean), 10.0, fs, fs / 2.0);
        let mut noise = WhiteNoise::new(3, sigma);
        let n: Vec<f32> = (0..80_000).map(|_| noise.next_sample() as f32).collect();
        let measured = 10.0 * (power(&clean) / power(&n)).log10();
        assert!((measured - 10.0).abs() < 0.1, "{measured} dB");
    }

    #[test]
    fn narrower_reference_band_means_more_total_noise() {
        // 0 dB in 2500 Hz at 8 kHz: total noise is 4000/2500 = 1.6x the signal.
        let sigma = noise_sigma(1.0, 0.0, 8000.0, REFERENCE_BANDWIDTH_HZ);
        assert!((sigma * sigma - 1.6).abs() < 1e-12);
    }

    #[test]
    fn add_noise_is_reproducible_by_seed() {
        let mut a = vec![0.1f32; 100];
        let mut b = a.clone();
        add_noise(&mut a, 8000.0, 3.0, 9);
        add_noise(&mut b, 8000.0, 3.0, 9);
        assert_eq!(a, b);
    }
}
