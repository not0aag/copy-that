//! How well the Morse decoder copies a signal with a stronger one beside it.
//!
//! ```console
//! cargo run --release --example morse_selectivity
//! ```
//!
//! The wanted call is at 700 Hz and 0 dB SNR in 2500 Hz. A second station
//! sends something else at 26 wpm, some distance away and some decibels
//! stronger. Each cell shows how many of the seeds copied the wanted call
//! exactly. The noise level is set against the wanted signal alone, so a
//! louder neighbour does not also bury the wanted one in noise.

use copythat::channel::{add_noise_for_power, power};
use copythat::modes::cw::{self, Keying};

const FS: f64 = 8000.0;
const SEEDS: u64 = 10;
const WANTED: &str = "CQ CQ DE VE3XYZ K";

fn main() {
    let a = Keying {
        tone_hz: 700.0,
        ..Keying::default()
    };
    let wanted = cw::synthesize(WANTED, FS, &a);
    let offsets = [75.0, 100.0, 150.0, 200.0, 300.0];
    let levels = [0.0, 10.0, 20.0, 30.0];
    println!("exact copies out of {SEEDS}, wanted signal at 0 dB SNR");
    print!("| neighbour |");
    for l in levels {
        print!(" +{l} dB |");
    }
    println!("\n| --- |{}", " --- |".repeat(levels.len()));
    for off in offsets {
        print!("| {off} Hz away |");
        for rel in levels {
            let b = Keying {
                tone_hz: 700.0 + off,
                wpm: 26.0,
                ..Keying::default()
            };
            let other = cw::synthesize("TEST K1ABC K1ABC TEST TEST", FS, &b);
            let g = 10f32.powf(rel as f32 / 20.0);
            let n = wanted.len().max(other.len());
            let mix: Vec<f32> = (0..n)
                .map(|i| wanted.get(i).copied().unwrap_or(0.0) + g * other.get(i).copied().unwrap_or(0.0))
                .collect();
            let good = (0..SEEDS)
                .filter(|&seed| {
                    let mut x = mix.clone();
                    add_noise_for_power(&mut x, power(&wanted), FS, 0.0, 500 + seed);
                    cw::decode(&x, FS, a.tone_hz) == WANTED
                })
                .count();
            print!(" {good} |");
        }
        println!();
    }
}
