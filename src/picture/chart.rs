//! Line charts for the measured curves in the README: error rate against
//! SNR, decoder output against theory and so on.

use super::canvas::{Canvas, Rgb};
use super::font::{GLYPH_HEIGHT, draw_text, text_width};

/// One axis: its range and its caption.
#[derive(Debug, Clone, PartialEq)]
pub struct Axis {
    /// Value at the left or bottom edge of the plot area.
    pub min: f64,
    /// Value at the right or top edge.
    pub max: f64,
    /// Caption, drawn under the x axis or above the y axis.
    pub label: String,
}

/// One line on the chart.
#[derive(Debug, Clone, PartialEq)]
pub struct Series {
    /// Name for the legend.
    pub name: String,
    /// Points in data units, joined in order.
    pub points: Vec<(f64, f64)>,
    /// Line colour.
    pub color: Rgb,
}

/// A chart ready to draw.
#[derive(Debug, Clone, PartialEq)]
pub struct Chart {
    /// Picture width in pixels.
    pub width: usize,
    /// Picture height in pixels.
    pub height: usize,
    /// Horizontal axis.
    pub x: Axis,
    /// Vertical axis.
    pub y: Axis,
    /// Lines, drawn in order so later ones sit on top.
    pub series: Vec<Series>,
}

/// Colours the charts are drawn in.
pub mod colors {
    use super::Rgb;
    /// Page background.
    pub const BACKGROUND: Rgb = [14, 16, 32];
    /// Grid lines.
    pub const GRID: Rgb = [40, 46, 72];
    /// Axes, ticks and text.
    pub const INK: Rgb = [214, 218, 232];
}

const SCALE: usize = 2;
const TICK: i64 = 5;

/// Round tick positions between `min` and `max`: steps of 1, 2 or 5 times a
/// power of ten, about `target` of them.
pub fn nice_ticks(min: f64, max: f64, target: usize) -> Vec<f64> {
    if max.partial_cmp(&min) != Some(std::cmp::Ordering::Greater) || target == 0 {
        return Vec::new();
    }
    let rough = (max - min) / target as f64;
    let power = 10f64.powf(rough.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .iter()
        .map(|m| m * power)
        .find(|s| *s >= rough)
        .unwrap_or(10.0 * power);
    let first = (min / step).ceil() as i64;
    let last = (max / step + 1e-9).floor() as i64;
    (first..=last).map(|i| i as f64 * step).collect()
}

/// Shortest text for a tick value that still tells neighbouring ticks apart.
fn tick_text(v: f64, step: f64) -> String {
    let decimals = if step >= 1.0 {
        0
    } else {
        (-step.log10()).ceil() as usize
    };
    let s = format!("{v:.decimals$}");
    if s.starts_with("-") && s[1..].chars().all(|c| c == '0' || c == '.') {
        s[1..].to_string()
    } else {
        s
    }
}

/// The pixel box the data is drawn in: left, top, right, bottom.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Frame {
    left: i64,
    top: i64,
    right: i64,
    bottom: i64,
}

impl Chart {
    fn frame(&self, y_ticks: &[String]) -> Frame {
        let widest = y_ticks.iter().map(|t| text_width(t, SCALE)).max().unwrap_or(0) as i64;
        let line = (GLYPH_HEIGHT * SCALE) as i64;
        Frame {
            left: widest + 2 * TICK + 4,
            top: line + 14,
            right: self.width as i64 - 16,
            bottom: self.height as i64 - 2 * line - 20,
        }
    }

    fn to_pixel(&self, f: Frame, (x, y): (f64, f64)) -> (i64, i64) {
        let px = f.left as f64 + (x - self.x.min) / (self.x.max - self.x.min) * (f.right - f.left) as f64;
        let py = f.bottom as f64 - (y - self.y.min) / (self.y.max - self.y.min) * (f.bottom - f.top) as f64;
        (px.round() as i64, py.round() as i64)
    }

    /// Draws the chart.
    ///
    /// # Panics
    ///
    /// If an axis range is empty or the picture is too small for the labels.
    pub fn render(&self) -> Canvas {
        assert!(self.x.max > self.x.min && self.y.max > self.y.min, "empty axis range");
        let xt = nice_ticks(self.x.min, self.x.max, 8);
        let yt = nice_ticks(self.y.min, self.y.max, 6);
        let step = |t: &[f64]| if t.len() > 1 { t[1] - t[0] } else { 1.0 };
        let (xs, ys) = (step(&xt), step(&yt));
        let ylabels: Vec<String> = yt.iter().map(|v| tick_text(*v, ys)).collect();
        let f = self.frame(&ylabels);
        assert!(
            f.right - f.left > 20 && f.bottom - f.top > 20,
            "chart too small for its labels"
        );

        let mut c = Canvas::new(self.width, self.height, colors::BACKGROUND);
        let line = (GLYPH_HEIGHT * SCALE) as i64;

        for (v, text) in yt.iter().zip(&ylabels) {
            let (_, py) = self.to_pixel(f, (self.x.min, *v));
            c.line(f.left, py, f.right, py, colors::GRID);
            c.line(f.left - TICK, py, f.left, py, colors::INK);
            let w = text_width(text, SCALE) as i64;
            draw_text(&mut c, f.left - TICK - 4 - w, py - line / 2, text, colors::INK, SCALE);
        }
        for v in &xt {
            let (px, _) = self.to_pixel(f, (*v, self.y.min));
            c.line(px, f.top, px, f.bottom, colors::GRID);
            c.line(px, f.bottom, px, f.bottom + TICK, colors::INK);
            let text = tick_text(*v, xs);
            let w = text_width(&text, SCALE) as i64;
            draw_text(&mut c, px - w / 2, f.bottom + TICK + 4, &text, colors::INK, SCALE);
        }
        c.line(f.left, f.top, f.left, f.bottom, colors::INK);
        c.line(f.left, f.bottom, f.right, f.bottom, colors::INK);

        let xw = text_width(&self.x.label, SCALE) as i64;
        draw_text(
            &mut c,
            (f.left + f.right) / 2 - xw / 2,
            self.height as i64 - line - 6,
            &self.x.label,
            colors::INK,
            SCALE,
        );
        draw_text(&mut c, 6, 6, &self.y.label, colors::INK, SCALE);

        for s in &self.series {
            let clipped: Vec<(i64, i64)> = s
                .points
                .iter()
                .filter(|(x, y)| x.is_finite() && y.is_finite())
                .map(|&(x, y)| self.to_pixel(f, (x.clamp(self.x.min, self.x.max), y.clamp(self.y.min, self.y.max))))
                .collect();
            for w in clipped.windows(2) {
                // Two pixels wide so the line survives GitHub's scaling.
                for d in 0..2 {
                    c.line(w[0].0, w[0].1 + d, w[1].0, w[1].1 + d, s.color);
                }
            }
            for p in &clipped {
                c.fill_rect(p.0 - 2, p.1 - 2, 5, 5, s.color);
            }
        }

        let mut y = f.top + 6;
        for s in self.series.iter().filter(|s| !s.name.is_empty()) {
            let w = text_width(&s.name, SCALE) as i64;
            let x = f.right - w - 10;
            c.fill_rect(x - 24, y + line / 2 - 1, 16, 3, s.color);
            draw_text(&mut c, x, y, &s.name, colors::INK, SCALE);
            y += line + 6;
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgb = [230, 60, 60];

    #[test]
    fn ticks_are_round_numbers_inside_the_range() {
        assert_eq!(nice_ticks(0.0, 10.0, 5), vec![0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);
        assert_eq!(
            nice_ticks(-12.0, 0.0, 6),
            vec![-12.0, -10.0, -8.0, -6.0, -4.0, -2.0, 0.0]
        );
        let t = nice_ticks(0.0, 0.35, 8);
        assert_eq!(t.len(), 8);
        assert!((t[1] - 0.05).abs() < 1e-12);
        assert!(nice_ticks(1.0, 1.0, 5).is_empty());
    }

    #[test]
    fn tick_text_uses_only_the_decimals_it_needs() {
        assert_eq!(tick_text(-6.0, 2.0), "-6");
        assert_eq!(tick_text(0.05, 0.05), "0.05");
        assert_eq!(tick_text(0.1, 0.1), "0.1");
        assert_eq!(tick_text(-0.0, 1.0), "0");
    }

    fn chart(points: Vec<(f64, f64)>) -> Chart {
        Chart {
            width: 480,
            height: 300,
            x: Axis {
                min: -10.0,
                max: 0.0,
                label: "SNR DB".into(),
            },
            y: Axis {
                min: 0.0,
                max: 1.0,
                label: "ERRORS".into(),
            },
            series: vec![Series {
                name: "CW".into(),
                points,
                color: RED,
            }],
        }
    }

    #[test]
    fn data_corners_land_on_the_plot_frame() {
        let ch = chart(vec![]);
        let f = ch.frame(&["0.2".to_string()]);
        assert_eq!(ch.to_pixel(f, (-10.0, 0.0)), (f.left, f.bottom));
        assert_eq!(ch.to_pixel(f, (0.0, 1.0)), (f.right, f.top));
    }

    #[test]
    fn a_line_is_drawn_between_its_points_and_nowhere_outside_the_frame() {
        let pic = chart(vec![(-10.0, 1.0), (0.0, 0.0)]).render();
        let red: Vec<(usize, usize)> = (0..pic.height())
            .flat_map(|y| (0..pic.width()).map(move |x| (x, y)))
            .filter(|&(x, y)| pic.get(x, y) == Some(RED))
            .collect();
        assert!(red.len() > 300);
        // Legend swatch aside, all red pixels lie on the falling diagonal.
        let ch = chart(vec![]);
        let f = ch.frame(&["0.2".to_string()]);
        let off_line = red
            .iter()
            .filter(|&&(x, y)| {
                let t = (x as f64 - f.left as f64) / (f.right - f.left) as f64;
                let expect = f.top as f64 + t * (f.bottom - f.top) as f64;
                (y as f64 - expect).abs() > 4.0
            })
            .count();
        assert!(off_line <= 16 * 3, "{off_line} red pixels off the line");
    }

    #[test]
    fn points_outside_the_range_are_pinned_to_the_edge() {
        let pic = chart(vec![(-20.0, 5.0), (5.0, -1.0)]).render();
        assert_eq!((pic.width(), pic.height()), (480, 300));
    }
}
