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

use copythat::channel::add_noise;
use copythat::measure::character_error_rate;
use copythat::modes::cw::{self, Keying};
use copythat::picture::chart::{Axis, Chart, Series};

const FS: f64 = 8000.0;
const SEEDS: u64 = 20;
const EXCHANGE: &str = "VE3XYZ DE K1ABC UR RST 579 579 NAME ALEN QTH TORONTO";

fn save(chart: &Chart, name: &str) {
    let path = format!("docs/images/{name}");
    let mut out = BufWriter::new(File::create(&path).expect("run from the repository root"));
    chart.render().write_png(&mut out).expect("write PNG");
    println!("wrote {path}");
}

/// Mean character error rate over the seeds, capped at 1 per message: past
/// that point the output is noise and the exact figure means nothing.
fn morse_cer(snr_db: f64) -> f64 {
    let k = Keying::default();
    let clean = cw::synthesize(EXCHANGE, FS, &k);
    let total: f64 = (0..SEEDS)
        .map(|seed| {
            let mut audio = clean.clone();
            add_noise(&mut audio, FS, snr_db, 1000 + seed);
            character_error_rate(EXCHANGE, &cw::decode(&audio, FS, k.tone_hz)).min(1.0)
        })
        .sum();
    total / SEEDS as f64
}

fn morse_error_rate() {
    println!("\nMorse, 20 wpm, {SEEDS} seeds per point");
    println!("| SNR in 2500 Hz | character error rate |\n| --- | --- |");
    let mut points = Vec::new();
    for snr in (-12..=0).map(f64::from) {
        let cer = morse_cer(snr);
        println!("| {snr} dB | {:.1}% |", 100.0 * cer);
        points.push((snr, cer));
    }
    let chart = Chart {
        width: 720,
        height: 400,
        x: Axis {
            min: -12.0,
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
    save(&chart, "cw-error-rate.png");
}

fn main() {
    morse_error_rate();
}
