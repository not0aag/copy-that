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

/// Magnitude response of `taps` at `freq_hz`, linear.
pub fn gain_at(taps: &[f64], sample_rate: f64, freq_hz: f64) -> f64 {
    let w = 2.0 * PI * freq_hz / sample_rate;
    let (re, im) = taps.iter().enumerate().fold((0.0, 0.0), |(re, im), (n, &h)| {
        (re + h * (w * n as f64).cos(), im - h * (w * n as f64).sin())
    });
    (re * re + im * im).sqrt()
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
}
