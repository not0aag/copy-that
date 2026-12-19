//! Mapping a level between 0 and 1 to a colour.

/// The colour maps the crate draws with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colormap {
    /// Black to white.
    Gray,
    /// The look most SDR programs use for waterfalls: black through deep
    /// blue, cyan and yellow to white. Brightness rises the whole way, so a
    /// stronger signal always reads as brighter, also in greyscale print.
    Waterfall,
}

/// Control points of the waterfall map, evenly spaced from 0 to 1.
const WATERFALL: [[u8; 3]; 6] = [
    [0, 0, 0],
    [12, 18, 92],
    [24, 110, 180],
    [80, 200, 170],
    [250, 220, 70],
    [255, 255, 255],
];

impl Colormap {
    /// The colour for `t`, clamped to [0, 1]. NaN draws as the bottom colour.
    pub fn rgb(self, t: f32) -> [u8; 3] {
        let t = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
        match self {
            Colormap::Gray => {
                let v = (t * 255.0).round() as u8;
                [v, v, v]
            }
            Colormap::Waterfall => {
                let x = t * (WATERFALL.len() - 1) as f32;
                let i = (x as usize).min(WATERFALL.len() - 2);
                let f = x - i as f32;
                let (a, b) = (WATERFALL[i], WATERFALL[i + 1]);
                std::array::from_fn(|c| (a[c] as f32 + (b[c] as f32 - a[c] as f32) * f).round() as u8)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rec. 709 luma, good enough to check the ordering of brightness.
    fn luma([r, g, b]: [u8; 3]) -> f32 {
        0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32
    }

    #[test]
    fn ends_are_black_and_white() {
        for map in [Colormap::Gray, Colormap::Waterfall] {
            assert_eq!(map.rgb(0.0), [0, 0, 0]);
            assert_eq!(map.rgb(1.0), [255, 255, 255]);
        }
    }

    #[test]
    fn out_of_range_and_nan_are_clamped() {
        let m = Colormap::Waterfall;
        assert_eq!(m.rgb(-3.0), m.rgb(0.0));
        assert_eq!(m.rgb(7.0), m.rgb(1.0));
        assert_eq!(m.rgb(f32::NAN), m.rgb(0.0));
    }

    #[test]
    fn brightness_never_falls() {
        let mut last = -1.0;
        for i in 0..=1000 {
            let y = luma(Colormap::Waterfall.rgb(i as f32 / 1000.0));
            assert!(y >= last - 0.5, "luma drops at t = {}", i as f32 / 1000.0);
            last = y;
        }
    }

    #[test]
    fn control_points_are_hit_exactly() {
        for (i, c) in WATERFALL.iter().enumerate() {
            assert_eq!(Colormap::Waterfall.rgb(i as f32 / 5.0), *c);
        }
    }
}
