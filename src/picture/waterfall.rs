//! Turning short-time spectra into a waterfall picture: frequency across,
//! time running down the page, level as colour.

use std::ops::Range;

use super::canvas::Canvas;
use super::colormap::Colormap;
use crate::dsp::spectrogram::Frame;

/// Which levels map to the bottom and top of the colour map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Levels {
    /// Level drawn as the darkest colour, in dB.
    pub floor_db: f32,
    /// Level drawn as the brightest colour, in dB.
    pub ceiling_db: f32,
}

impl Levels {
    /// Picks a range from the data: the floor at the median level, so the
    /// noise sits in the dark half of the map, and the ceiling a little
    /// above the loudest bin. A fixed range would make quiet recordings
    /// black and loud ones a white sheet.
    pub fn auto(frames: &[Frame], bins: Range<usize>) -> Self {
        let mut all: Vec<f32> = frames.iter().flat_map(|f| f[bins.clone()].iter().copied()).collect();
        if all.is_empty() {
            return Self {
                floor_db: -100.0,
                ceiling_db: 0.0,
            };
        }
        all.sort_by(f32::total_cmp);
        let floor = all[all.len() / 2];
        let top = all[all.len() - 1];
        Self {
            floor_db: floor,
            ceiling_db: top.max(floor + 10.0) + 3.0,
        }
    }

    fn position(&self, db: f32) -> f32 {
        (db - self.floor_db) / (self.ceiling_db - self.floor_db)
    }
}

/// Draws one row per frame and one column per bin in `bins`.
///
/// # Panics
///
/// If there are no frames, `bins` is empty, or `bins` runs past a frame.
pub fn render(frames: &[Frame], bins: Range<usize>, levels: Levels, map: Colormap) -> Canvas {
    assert!(!frames.is_empty() && !bins.is_empty(), "nothing to draw");
    let mut canvas = Canvas::new(bins.len(), frames.len(), map.rgb(0.0));
    for (y, frame) in frames.iter().enumerate() {
        for (x, &db) in frame[bins.clone()].iter().enumerate() {
            canvas.set(x as i64, y as i64, map.rgb(levels.position(db)));
        }
    }
    canvas
}

/// Like [`render`] turned on its side: time runs left to right and
/// frequency rises up the picture, one column per frame and `row_height`
/// pixels per bin. This is the shape that fits a README page, where a
/// message is long and the passband of interest is narrow.
///
/// # Panics
///
/// As [`render`], or if `row_height` is zero.
pub fn render_across(frames: &[Frame], bins: Range<usize>, levels: Levels, map: Colormap, row_height: usize) -> Canvas {
    assert!(
        !frames.is_empty() && !bins.is_empty() && row_height > 0,
        "nothing to draw"
    );
    let h = bins.len() * row_height;
    let mut canvas = Canvas::new(frames.len(), h, map.rgb(0.0));
    for (x, frame) in frames.iter().enumerate() {
        for (i, &db) in frame[bins.clone()].iter().enumerate() {
            let top = (h - (i + 1) * row_height) as i64;
            canvas.fill_rect(x as i64, top, 1, row_height as i64, map.rgb(levels.position(db)));
        }
    }
    canvas
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::oscillator::Oscillator;
    use crate::dsp::spectrogram::Spectrogram;
    use crate::dsp::window::Window;

    #[test]
    fn a_tone_draws_a_bright_column_and_noise_stays_dark() {
        let fs = 8000.0;
        let mut osc = Oscillator::new(fs, 1000.0);
        let mut rng = crate::dsp::noise::Rng::new(5);
        let x: Vec<f32> = (0..16_000)
            .map(|_| 0.3 * osc.next_sample() + 0.01 * (rng.uniform() as f32 - 0.5))
            .collect();
        let s = Spectrogram::new(256, 256, Window::BlackmanHarris);
        let frames = s.frames(&x);
        let levels = Levels::auto(&frames, 0..s.bins());
        let pic = render(&frames, 0..s.bins(), levels, Colormap::Gray);
        assert_eq!((pic.width(), pic.height()), (129, frames.len()));
        let tone_col = 32;
        for y in 0..pic.height() {
            assert!(pic.get(tone_col, y).unwrap()[0] > 200, "row {y}");
            assert!(pic.get(100, y).unwrap()[0] < 128, "row {y}");
        }
    }

    #[test]
    fn auto_levels_put_the_median_at_the_floor() {
        let frames = vec![vec![-90.0, -80.0, -70.0, -20.0, -60.0]];
        let l = Levels::auto(&frames, 0..5);
        assert_eq!(l.floor_db, -70.0);
        assert_eq!(l.ceiling_db, -17.0);
    }

    #[test]
    fn a_silent_input_still_gets_a_usable_range() {
        let frames = vec![vec![-200.0; 8]; 3];
        let l = Levels::auto(&frames, 0..8);
        assert!(l.ceiling_db > l.floor_db);
    }

    #[test]
    fn bins_select_a_slice_of_the_spectrum() {
        let frames = vec![vec![0.0, -10.0, -20.0, -30.0]; 2];
        let pic = render(
            &frames,
            1..3,
            Levels {
                floor_db: -20.0,
                ceiling_db: -10.0,
            },
            Colormap::Gray,
        );
        assert_eq!(pic.width(), 2);
        assert_eq!(pic.get(0, 0), Some([255, 255, 255]));
        assert_eq!(pic.get(1, 0), Some([0, 0, 0]));
    }

    #[test]
    fn across_is_the_same_picture_turned_with_low_frequencies_at_the_bottom() {
        let frames: Vec<Frame> = (0..4)
            .map(|t| (0..3).map(|b| -10.0 * (t + 4 * b) as f32).collect())
            .collect();
        let levels = Levels {
            floor_db: -110.0,
            ceiling_db: 0.0,
        };
        let down = render(&frames, 0..3, levels, Colormap::Gray);
        let across = render_across(&frames, 0..3, levels, Colormap::Gray, 2);
        assert_eq!((across.width(), across.height()), (4, 6));
        for t in 0..4 {
            for b in 0..3 {
                let want = down.get(b, t);
                assert_eq!(across.get(t, 5 - 2 * b), want, "frame {t} bin {b}");
                assert_eq!(across.get(t, 4 - 2 * b), want, "frame {t} bin {b}");
            }
        }
    }
}
