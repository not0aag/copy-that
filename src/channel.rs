//! Things that happen to a signal between transmitter and decoder.
//!
//! Additive noise and fading. Drift belongs to the transmitter and lives in
//! each mode's encoder. Fading and noise live here so a test can stack them
//! in the order a real path applies them: fade the signal, then add noise.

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
    let signal = power(samples);
    add_noise_for_power(samples, signal, sample_rate, snr_db, seed);
}

/// Adds white Gaussian noise for the given SNR against a signal power the
/// caller measured, so the buffer can hold more than the signal itself.
pub fn add_noise_for_power(samples: &mut [f32], signal_power: f64, sample_rate: f64, snr_db: f64, seed: u64) {
    let sigma = noise_sigma(signal_power, snr_db, sample_rate, REFERENCE_BANDWIDTH_HZ);
    let mut noise = WhiteNoise::new(seed, sigma);
    for s in samples {
        *s += noise.next_sample() as f32;
    }
}

/// Puts `signal` between `margin_s` seconds of silence on each side and adds
/// noise for `snr_db`, measured against the signal alone.
///
/// A receiver is always listening before a transmission starts and after it
/// ends, so a decoder has to cope with noise on both sides. A test buffer
/// that starts on the first key-down skips that, and also hands the
/// decoder's filters an unnaturally clean start.
pub fn on_air(signal: &[f32], margin_s: f64, sample_rate: f64, snr_db: f64, seed: u64) -> Vec<f32> {
    let margin = (margin_s * sample_rate).round() as usize;
    let mut out = vec![0.0; margin];
    out.extend_from_slice(signal);
    out.resize(out.len() + margin, 0.0);
    add_noise_for_power(&mut out, power(signal), sample_rate, snr_db, seed);
    out
}

/// Slow fading ("QSB"): multiplies the signal by a gain that wanders the way
/// a signal arriving over the ionosphere does.
///
/// The gain is the magnitude of a complex Gaussian process low-pass filtered
/// to `fade_hz`, so it follows a Rayleigh distribution: most of the time near
/// its mean, now and then deep in a fade (below a tenth of the mean power
/// about a tenth of the time). It is scaled to unit mean power over the
/// buffer, so an SNR measured afterwards still means what it says on
/// average. For a narrowband mode such as Morse, flat fading like this is
/// the whole story; the frequency-selective two-path model matters for the
/// wider modes later.
pub fn fade(samples: &mut [f32], sample_rate: f64, fade_hz: f64, seed: u64) {
    use crate::dsp::fir::{Fir, lowpass};
    use crate::dsp::noise::Rng;
    // Make the gain at 100 Hz and interpolate: fades are far slower than
    // that, and a narrow filter is cheap at the low rate.
    const CONTROL_HZ: f64 = 100.0;
    let n = (samples.len() as f64 / sample_rate * CONTROL_HZ).ceil() as usize + 2;
    let taps = ((8.0 * CONTROL_HZ / fade_hz).round() as usize) | 1;
    let (mut fi, mut fq) = (
        Fir::new(lowpass(CONTROL_HZ, fade_hz, taps)),
        Fir::new(lowpass(CONTROL_HZ, fade_hz, taps)),
    );
    let mut rng = Rng::new(seed);
    let mut spare = None;
    // Run the filters through their length first so the gain starts settled.
    let gains: Vec<f64> = (0..taps + n)
        .map(|_| {
            let i = fi.process(rng.gaussian(&mut spare));
            let q = fq.process(rng.gaussian(&mut spare));
            (i * i + q * q).sqrt()
        })
        .skip(taps)
        .collect();
    let mean_power = gains.iter().map(|g| g * g).sum::<f64>() / gains.len() as f64;
    let scale = 1.0 / mean_power.sqrt();
    for (k, s) in samples.iter_mut().enumerate() {
        let t = k as f64 / sample_rate * CONTROL_HZ;
        let j = t as usize;
        let g = gains[j] + (t - j as f64) * (gains[j + 1] - gains[j]);
        *s *= (g * scale) as f32;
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

    #[test]
    fn on_air_measures_snr_on_the_signal_not_the_margins() {
        let fs = 8000.0;
        let mut osc = Oscillator::new(fs, 700.0);
        let tone: Vec<f32> = (0..16_000).map(|_| 0.5 * osc.next_sample()).collect();
        let padded = on_air(&tone, 1.0, fs, 0.0, 4);
        assert_eq!(padded.len(), 16_000 + 2 * 8000);
        // The margins hold noise only; its power is set by the tone's, so a
        // 0 dB in 2500 Hz figure means 1.6x the tone's power over 4 kHz.
        let noise_only = power(&padded[..8000]);
        assert!((noise_only / power(&tone) - 1.6).abs() < 0.1, "{noise_only}");
        // Padding with silence and calling add_noise would have diluted the
        // signal power by half and added 3 dB less noise.
        let mut diluted = vec![0.0f32; 8000];
        diluted.extend(&tone);
        diluted.extend(vec![0.0f32; 8000]);
        add_noise(&mut diluted, fs, 0.0, 4);
        assert!(power(&diluted[..8000]) < 0.6 * noise_only);
    }

    #[test]
    fn fading_keeps_mean_power_and_follows_rayleigh_statistics() {
        let fs = 8000.0;
        let seconds = 600.0;
        let mut x = vec![1.0f32; (seconds * fs) as usize];
        fade(&mut x, fs, 0.5, 21);
        assert!((power(&x) - 1.0).abs() < 0.02, "{}", power(&x));
        // For Rayleigh fading, power below p times the mean happens with
        // probability 1 - exp(-p).
        let below = |p: f32| x.iter().filter(|&&g| g * g < p).count() as f64 / x.len() as f64;
        assert!((below(0.1) - (1.0 - (-0.1f64).exp())).abs() < 0.02, "{}", below(0.1));
        assert!((below(1.0) - (1.0 - (-1.0f64).exp())).abs() < 0.03, "{}", below(1.0));
    }

    #[test]
    fn slower_fading_changes_less_from_one_moment_to_the_next() {
        let fs = 1000.0;
        let change = |fade_hz: f64| {
            let mut x = vec![1.0f32; 200_000];
            fade(&mut x, fs, fade_hz, 5);
            // Mean change in gain over a tenth of a second.
            x.windows(101).map(|w| (w[100] - w[0]).abs() as f64).sum::<f64>() / (x.len() - 100) as f64
        };
        assert!(change(0.2) < 0.5 * change(2.0));
    }
}
