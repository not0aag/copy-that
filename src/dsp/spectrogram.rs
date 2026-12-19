//! Short-time spectra: the numbers behind a waterfall picture.

use super::fft::{Complex, Fft};
use super::window::Window;

/// Settings for a short-time Fourier transform.
#[derive(Debug, Clone)]
pub struct Spectrogram {
    fft: Fft,
    hop: usize,
    window: Vec<f64>,
    gain: f64,
}

/// One column of a waterfall: the level in each frequency bin, in dB
/// relative to a full-scale sine.
pub type Frame = Vec<f32>;

impl Spectrogram {
    /// Frames of `size` samples (a power of two), one every `hop` samples.
    ///
    /// # Panics
    ///
    /// If `size` is not a power of two or `hop` is zero.
    pub fn new(size: usize, hop: usize, window: Window) -> Self {
        assert!(hop > 0, "hop must be at least one sample");
        Self {
            fft: Fft::new(size),
            hop,
            window: window.coefficients(size),
            gain: window.coherent_gain(size),
        }
    }

    /// Number of bins per frame, from DC up to and including half the sample
    /// rate.
    pub fn bins(&self) -> usize {
        self.fft.len() / 2 + 1
    }

    /// Width of one bin in Hz.
    pub fn bin_hz(&self, sample_rate: f64) -> f64 {
        sample_rate / self.fft.len() as f64
    }

    /// Spacing of the frames in samples.
    pub fn hop(&self) -> usize {
        self.hop
    }

    /// The level of every bin in every frame. A bin-centred sine of
    /// amplitude A reads 20 log10(A) dB; silence reads -200 dB rather than
    /// minus infinity.
    pub fn frames(&self, samples: &[f32]) -> Vec<Frame> {
        let n = self.fft.len();
        if samples.len() < n {
            return Vec::new();
        }
        let scale = 2.0 / (n as f64 * self.gain);
        let mut buf = vec![Complex::default(); n];
        (0..=(samples.len() - n) / self.hop)
            .map(|f| {
                let start = f * self.hop;
                for ((b, &s), &w) in buf.iter_mut().zip(&samples[start..start + n]).zip(&self.window) {
                    *b = Complex::new(s as f64 * w, 0.0);
                }
                self.fft.forward(&mut buf);
                buf[..self.bins()]
                    .iter()
                    .map(|c| {
                        let amp = c.norm_sqr().sqrt() * scale;
                        (20.0 * amp.max(1e-10).log10()) as f32
                    })
                    .collect()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::oscillator::Oscillator;

    fn tone(fs: f64, hz: f64, amp: f32, len: usize) -> Vec<f32> {
        let mut osc = Oscillator::new(fs, hz);
        (0..len).map(|_| amp * osc.next_sample()).collect()
    }

    fn peak(frame: &[f32]) -> (usize, f32) {
        frame
            .iter()
            .copied()
            .enumerate()
            .fold((0, f32::MIN), |b, (i, v)| if v > b.1 { (i, v) } else { b })
    }

    #[test]
    fn frame_count_and_bin_layout() {
        let s = Spectrogram::new(256, 64, Window::Hann);
        assert_eq!(s.bins(), 129);
        assert_eq!(s.bin_hz(8000.0), 31.25);
        assert_eq!(s.frames(&vec![0.0; 1000]).len(), 1 + (1000 - 256) / 64);
        assert!(s.frames(&[0.0; 100]).is_empty());
    }

    #[test]
    fn a_tone_reads_its_level_in_its_bin() {
        let s = Spectrogram::new(256, 128, Window::Hann);
        // 1000 Hz is bin 32 exactly at 8 kHz with 256 points.
        for frame in s.frames(&tone(8000.0, 1000.0, 0.5, 4096)) {
            let (bin, db) = peak(&frame);
            assert_eq!(bin, 32);
            assert!((db - 20.0 * 0.5f32.log10()).abs() < 0.01, "{db} dB");
        }
    }

    #[test]
    fn blackman_harris_keeps_a_weak_tone_visible_beside_a_strong_one() {
        // A -80 dB tone 60 Hz (under eight bins) from a full-scale one, both
        // half a bin off centre so the windows leak as they would on air. With
        // Hann the strong tone's skirt is already near -60 dB there and the
        // weak tone barely moves its bin; Blackman-Harris's skirt is below
        // -90 dB, so the weak tone stands well clear of it.
        let fs = 8000.0;
        let strong = tone(fs, 1003.9, 1.0, 8192);
        let weak = tone(fs, 1063.9, 10f32.powf(-80.0 / 20.0), 8192);
        let mix: Vec<f32> = strong.iter().zip(&weak).map(|(a, b)| a + b).collect();
        let lift = |w: Window| {
            let s = Spectrogram::new(1024, 1024, w);
            let bin = (1063.9 / s.bin_hz(fs)).round() as usize;
            s.frames(&mix)[0][bin] - s.frames(&strong)[0][bin]
        };
        let (bh, hann) = (lift(Window::BlackmanHarris), lift(Window::Hann));
        assert!(bh > 6.0, "Blackman-Harris lift {bh:.2} dB");
        assert!(hann < 1.0, "Hann lift {hann:.2} dB");
    }

    #[test]
    fn a_tone_that_starts_late_appears_in_the_right_frames() {
        let fs = 8000.0;
        let mut x = vec![0.0f32; 4000];
        x.extend(tone(fs, 1500.0, 0.5, 4000));
        let s = Spectrogram::new(256, 250, Window::Hann);
        let frames = s.frames(&x);
        let bin = (1500.0 / s.bin_hz(fs)).round() as usize;
        for (i, f) in frames.iter().enumerate() {
            let end = i * 250 + 256;
            if end <= 4000 {
                assert!(f[bin] < -150.0, "frame {i} should be silent");
            } else if i * 250 >= 4000 {
                assert!(f[bin] > -10.0, "frame {i} should hold the tone");
            }
        }
    }
}
