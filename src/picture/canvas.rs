//! An RGB pixel buffer to draw into and save as PNG.

use std::io::{self, Write};

use crate::io::png::{self, ColorType};

/// An RGB colour.
pub type Rgb = [u8; 3];

/// A width x height grid of RGB pixels, origin at the top left.
#[derive(Debug, Clone, PartialEq)]
pub struct Canvas {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

impl Canvas {
    /// A canvas filled with one colour.
    ///
    /// # Panics
    ///
    /// If either side is zero.
    pub fn new(width: usize, height: usize, background: Rgb) -> Self {
        assert!(width > 0 && height > 0, "a canvas needs at least one pixel");
        Self {
            width,
            height,
            pixels: background.repeat(width * height),
        }
    }

    /// Width in pixels.
    pub fn width(&self) -> usize {
        self.width
    }

    /// Height in pixels.
    pub fn height(&self) -> usize {
        self.height
    }

    /// The colour at (x, y), or `None` outside the canvas.
    pub fn get(&self, x: usize, y: usize) -> Option<Rgb> {
        (x < self.width && y < self.height).then(|| {
            let i = 3 * (y * self.width + x);
            [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]]
        })
    }

    /// Sets one pixel. Points outside the canvas are ignored, so shapes can
    /// run off the edge without every caller clipping them.
    pub fn set(&mut self, x: i64, y: i64, color: Rgb) {
        if x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height {
            let i = 3 * (y as usize * self.width + x as usize);
            self.pixels[i..i + 3].copy_from_slice(&color);
        }
    }

    /// Fills the rectangle with top-left corner (x, y), clipped to the canvas.
    pub fn fill_rect(&mut self, x: i64, y: i64, w: i64, h: i64, color: Rgb) {
        let (x0, y0) = (x.max(0), y.max(0));
        let x1 = (x + w).min(self.width as i64);
        let y1 = (y + h).min(self.height as i64);
        for yy in y0..y1 {
            for xx in x0..x1 {
                self.set(xx, yy, color);
            }
        }
    }

    /// A straight line from (x0, y0) to (x1, y1), both ends included
    /// (Bresenham).
    pub fn line(&mut self, x0: i64, y0: i64, x1: i64, y1: i64, color: Rgb) {
        let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
        let (sx, sy) = ((x1 - x0).signum(), (y1 - y0).signum());
        let (mut x, mut y, mut err) = (x0, y0, dx + dy);
        loop {
            self.set(x, y, color);
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    /// Saves the canvas as an 8-bit RGB PNG.
    pub fn write_png(&self, w: &mut impl Write) -> io::Result<()> {
        png::write(w, self.width as u32, self.height as u32, ColorType::Rgb, &self.pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgb = [255, 0, 0];
    const BLACK: Rgb = [0, 0, 0];

    fn count(c: &Canvas, color: Rgb) -> usize {
        (0..c.height())
            .flat_map(|y| (0..c.width()).map(move |x| (x, y)))
            .filter(|&(x, y)| c.get(x, y) == Some(color))
            .count()
    }

    #[test]
    fn drawing_off_the_edge_is_clipped() {
        let mut c = Canvas::new(10, 8, BLACK);
        c.set(-1, 0, RED);
        c.set(10, 0, RED);
        c.set(0, 8, RED);
        assert_eq!(count(&c, RED), 0);
        c.fill_rect(-5, -5, 8, 7, RED);
        assert_eq!(count(&c, RED), 3 * 2);
        assert_eq!(c.get(10, 0), None);
    }

    #[test]
    fn lines_include_both_ends_and_have_no_gaps() {
        let mut c = Canvas::new(20, 20, BLACK);
        c.line(2, 3, 17, 9, RED);
        assert_eq!(c.get(2, 3), Some(RED));
        assert_eq!(c.get(17, 9), Some(RED));
        // A shallow line sets exactly one pixel per column.
        assert_eq!(count(&c, RED), 16);
        for x in 2..=17 {
            assert_eq!((0..20).filter(|&y| c.get(x, y) == Some(RED)).count(), 1, "column {x}");
        }
    }

    #[test]
    fn lines_draw_the_same_pixels_in_either_direction_for_axis_and_diagonal_cases() {
        for (x0, y0, x1, y1) in [(0, 5, 9, 5), (4, 0, 4, 9), (0, 0, 9, 9), (9, 0, 0, 9)] {
            let mut a = Canvas::new(10, 10, BLACK);
            let mut b = Canvas::new(10, 10, BLACK);
            a.line(x0, y0, x1, y1, RED);
            b.line(x1, y1, x0, y0, RED);
            assert_eq!(a, b);
            assert_eq!(count(&a, RED), 10);
        }
    }

    #[test]
    fn png_has_the_canvas_size() {
        let mut out = Vec::new();
        Canvas::new(33, 7, RED).write_png(&mut out).unwrap();
        assert_eq!(u32::from_be_bytes(out[16..20].try_into().unwrap()), 33);
        assert_eq!(u32::from_be_bytes(out[20..24].try_into().unwrap()), 7);
    }
}
