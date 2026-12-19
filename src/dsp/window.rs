//! Window functions for the short-time spectra.
//!
//! These are the periodic ("DFT-even") forms: a window of length N is the
//! first N points of a symmetric window of length N + 1, which is what
//! overlapped spectral frames want.

use std::f64::consts::TAU;

/// The windows the crate uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Window {
    /// No taper. Narrowest main lobe, sidelobes at -13 dB.
    Rectangular,
    /// Raised cosine. Sidelobes at -31 dB, falling fast.
    Hann,
    /// Four-term Blackman-Harris. Sidelobes near -92 dB, for waterfalls where
    /// a strong carrier must not hide a weak signal beside it.
    BlackmanHarris,
}

impl Window {
    /// The window's `n` coefficients.
    pub fn coefficients(self, n: usize) -> Vec<f64> {
        (0..n)
            .map(|i| {
                let x = TAU * i as f64 / n as f64;
                match self {
                    Window::Rectangular => 1.0,
                    Window::Hann => 0.5 - 0.5 * x.cos(),
                    Window::BlackmanHarris => {
                        0.35875 - 0.48829 * x.cos() + 0.14128 * (2.0 * x).cos() - 0.01168 * (3.0 * x).cos()
                    }
                }
            })
            .collect()
    }

    /// Mean of the coefficients: how much a bin-centred tone's amplitude is
    /// reduced by the window. Spectra divide by it to read in signal units.
    pub fn coherent_gain(self, n: usize) -> f64 {
        self.coefficients(n).iter().sum::<f64>() / n as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::fft::{Complex, Fft};

    /// Highest sidelobe in dB relative to the main lobe peak, from a heavily
    /// zero-padded transform of the window.
    fn highest_sidelobe_db(w: Window) -> f64 {
        let n = 64;
        let pad = 8192;
        let mut buf = vec![Complex::default(); pad];
        for (b, c) in buf.iter_mut().zip(w.coefficients(n)) {
            b.re = c;
        }
        Fft::new(pad).forward(&mut buf);
        let mag: Vec<f64> = buf[..pad / 2].iter().map(|c| c.norm_sqr()).collect();
        let first_null = (1..mag.len() - 1)
            .find(|&k| mag[k] < mag[k - 1] && mag[k] <= mag[k + 1])
            .unwrap();
        let side = mag[first_null..].iter().cloned().fold(0.0, f64::max);
        10.0 * (side / mag[0]).log10()
    }

    #[test]
    fn sidelobes_match_the_textbook_figures() {
        let rect = highest_sidelobe_db(Window::Rectangular);
        let hann = highest_sidelobe_db(Window::Hann);
        let bh = highest_sidelobe_db(Window::BlackmanHarris);
        assert!((-13.6..-13.0).contains(&rect), "rectangular {rect:.1} dB");
        assert!((-32.0..-31.0).contains(&hann), "Hann {hann:.1} dB");
        assert!((-93.0..-91.0).contains(&bh), "Blackman-Harris {bh:.1} dB");
    }

    #[test]
    fn coherent_gains() {
        assert!((Window::Rectangular.coherent_gain(256) - 1.0).abs() < 1e-12);
        assert!((Window::Hann.coherent_gain(256) - 0.5).abs() < 1e-12);
        assert!((Window::BlackmanHarris.coherent_gain(256) - 0.35875).abs() < 1e-12);
    }

    #[test]
    fn periodic_form_starts_at_zero_and_peaks_at_the_centre() {
        let w = Window::Hann.coefficients(8);
        assert!(w[0].abs() < 1e-15);
        assert!((w[4] - 1.0).abs() < 1e-15);
        assert!((w[1] - w[7]).abs() < 1e-15);
    }
}
