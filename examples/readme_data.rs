//! Regenerates every number and picture in the README.
//!
//! ```console
//! cargo run --release --example readme_data
//! ```
//!
//! Pictures go to `docs/images/`; the tables are printed so they can be
//! pasted into the README. Everything is seeded, so a rerun on any machine
//! gives the same bytes.

use std::fs::File;
use std::io::BufWriter;

use copythat::channel::{fade, on_air};
use copythat::dsp::spectrogram::Spectrogram;
use copythat::dsp::window::Window;
use copythat::measure::character_error_rate;
use copythat::modes::cw::{self, Keying};
use copythat::picture::canvas::Canvas;
use copythat::picture::chart::{Axis, Chart, Series, colors};
use copythat::picture::colormap::Colormap;
use copythat::picture::font::{GLYPH_HEIGHT, draw_text, text_width};
use copythat::picture::waterfall::{self, Levels};

const FS: f64 = 8000.0;
const SEEDS: u64 = 20;
/// Noise before and after each message, as a receiver hears it.
const MARGIN_S: f64 = 0.5;
const EXCHANGE: &str = "VE3XYZ DE K1ABC UR RST 579 579 NAME ALEN QTH TORONTO";

fn save(picture: &Canvas, name: &str) {
    let path = format!("docs/images/{name}");
    let mut out = BufWriter::new(File::create(&path).expect("run from the repository root"));
    picture.write_png(&mut out).expect("write PNG");
    println!("wrote {path}");
}

/// A call heard at -6 dB, near the edge of what the decoder copies: the
/// waterfall of the audio with the decoder's output printed under it.
fn morse_waterfall() {
    let text = "CQ CQ DE VE3XYZ VE3XYZ K";
    let snr = -6.0;
    let k = Keying::default();
    let audio = on_air(&cw::synthesize(text, FS, &k), MARGIN_S, FS, snr, 7);
    println!("\nwaterfall at {snr} dB:");
    waterfall_with_copy(&audio, text, k.tone_hz, "cw-waterfall.png");
}

/// The same call fading in and out about every two seconds, at 10 dB on
/// average. The first seed tried, not a chosen one.
fn morse_fading_waterfall() {
    let text = "CQ CQ DE VE3XYZ VE3XYZ K";
    let k = Keying::default();
    let mut signal = cw::synthesize(text, FS, &k);
    fade(&mut signal, FS, 0.5, 1);
    let audio = on_air(&signal, MARGIN_S, FS, 10.0, 1);
    println!("\nwaterfall with 0.5 Hz fading at 10 dB:");
    waterfall_with_copy(&audio, text, k.tone_hz, "cw-fading.png");
}

/// Draws the waterfall of `audio` around `tone_hz` with the sent text and
/// the decoder's output under it.
fn waterfall_with_copy(audio: &[f32], text: &str, tone_hz: f64, name: &str) {
    let decoded = cw::decode(audio, FS, tone_hz);
    println!("sent {text:?}, decoded {decoded:?}");

    let spec = Spectrogram::new(512, 160, Window::BlackmanHarris);
    let frames = spec.frames(audio);
    let bin_hz = spec.bin_hz(FS);
    let (lo, hi) = ((450.0 / bin_hz) as usize, (950.0 / bin_hz) as usize);
    let levels = Levels::auto(&frames, lo..hi);
    let row = 5;
    let fall = waterfall::render_across(&frames, lo..hi, levels, Colormap::Waterfall, row);

    let scale = 2;
    let line = (GLYPH_HEIGHT * scale) as i64;
    let left = 90;
    let top = 14;
    let width = left as usize + fall.width() + 20;
    let height = top as usize + fall.height() + 3 * line as usize + 44;
    let mut pic = Canvas::new(width, height, colors::BACKGROUND);
    for y in 0..fall.height() {
        for x in 0..fall.width() {
            pic.set(left + x as i64, top + y as i64, fall.get(x, y).expect("inside"));
        }
    }
    // Frequency labels: the bin a frequency falls in, counted up from the bottom.
    for hz in [500.0, 700.0, 900.0] {
        let y = top + fall.height() as i64 - ((hz / bin_hz - lo as f64 + 0.5) * row as f64) as i64;
        pic.line(left - 6, y, left - 1, y, colors::INK);
        let label = format!("{hz:.0} HZ");
        draw_text(
            &mut pic,
            left - 10 - text_width(&label, scale) as i64,
            y - line / 2,
            &label,
            colors::INK,
            scale,
        );
    }
    // Time ticks every two seconds.
    let seconds_per_column = spec.hop() as f64 / FS;
    let bottom = top + fall.height() as i64;
    let mut t = 0.0;
    while t / seconds_per_column < fall.width() as f64 {
        let x = left + (t / seconds_per_column) as i64;
        pic.line(x, bottom, x, bottom + 5, colors::INK);
        let label = format!("{t:.0} S");
        draw_text(
            &mut pic,
            x - text_width(&label, scale) as i64 / 2,
            bottom + 9,
            &label,
            colors::INK,
            scale,
        );
        t += 2.0;
    }
    draw_text(
        &mut pic,
        left,
        bottom + line + 20,
        &format!("SENT     {text}"),
        colors::INK,
        scale,
    );
    draw_text(
        &mut pic,
        left,
        bottom + 2 * line + 28,
        &format!("DECODED  {decoded}"),
        [250, 220, 70],
        scale,
    );
    save(&pic, name);
}

/// Mean character error rate over the seeds, capped at 1 per message: past
/// that point the output is noise and the exact figure means nothing.
fn morse_cer(snr_db: f64) -> f64 {
    let k = Keying::default();
    let clean = cw::synthesize(EXCHANGE, FS, &k);
    let total: f64 = (0..SEEDS)
        .map(|seed| {
            let audio = on_air(&clean, MARGIN_S, FS, snr_db, 1000 + seed);
            character_error_rate(EXCHANGE, &cw::decode(&audio, FS, k.tone_hz)).min(1.0)
        })
        .sum();
    total / SEEDS as f64
}

fn morse_error_rate() {
    println!("\nMorse, 20 wpm, {SEEDS} seeds per point");
    println!("| SNR in 2500 Hz | character error rate |\n| --- | --- |");
    let mut points = Vec::new();
    for snr in (-15..=0).map(f64::from) {
        let cer = morse_cer(snr);
        println!("| {snr} dB | {:.1}% |", 100.0 * cer);
        points.push((snr, cer));
    }
    let chart = Chart {
        width: 720,
        height: 400,
        x: Axis {
            min: -15.0,
            max: 0.0,
            label: "SNR IN 2500 HZ (DB)".into(),
        },
        y: Axis {
            min: 0.0,
            max: 1.0,
            label: "CHARACTERS WRONG (FRACTION)".into(),
        },
        series: vec![Series {
            name: "MORSE 20 WPM".into(),
            points,
            color: [250, 220, 70],
        }],
    };
    save(&chart.render(), "cw-error-rate.png");
}

fn main() {
    morse_waterfall();
    morse_fading_waterfall();
    morse_error_rate();
}
