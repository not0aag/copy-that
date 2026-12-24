//! Which detector bandwidth copies Morse best at each sending speed.
//!
//! ```console
//! cargo run --release --example morse_bandwidth
//! ```
//!
//! For each speed, the SNR is set so every speed gets the same energy per
//! dit as 20 wpm at the stated level (a faster sender puts less energy into
//! each element). The fixed column is the 40 Hz first pass alone; the
//! others are a second pass with the half-amplitude point at c / dit, the
//! dit taken from the first pass. 10 seeds per cell.

use copythat::channel::on_air;
use copythat::measure::character_error_rate;
use copythat::modes::cw::{self, DEFAULT_BANDWIDTH_HZ, Keying};

const FS: f64 = 8000.0;
const SEEDS: u64 = 10;
const EXCHANGE: &str = "VE3XYZ DE K1ABC UR RST 579 579 NAME ALEN QTH TORONTO";

fn main() {
    let cs = [1.0, 0.8, 0.65, 0.5];
    print!("| wpm | SNR | fixed 40 Hz |");
    for c in cs {
        print!(" c = {c} |");
    }
    println!("\n| --- | --- | --- |{}", " --- |".repeat(cs.len()));
    for wpm in [10.0, 20.0, 35.0, 50.0] {
        let k = Keying {
            wpm,
            ..Keying::default()
        };
        let clean = cw::synthesize(EXCHANGE, FS, &k);
        for at_20 in [-9.0, -11.0] {
            let snr = at_20 + 10.0 * (wpm / 20.0f64).log10();
            print!("| {wpm} | {snr:.1} dB |");
            let mut cells = vec![0.0; cs.len() + 1];
            for seed in 0..SEEDS {
                let audio = on_air(&clean, 0.5, FS, snr, 3000 + seed);
                let first = cw::detect_keying(&audio, FS, k.tone_hz, DEFAULT_BANDWIDTH_HZ);
                cells[0] += character_error_rate(EXCHANGE, &cw::decode_runs(&first)).min(1.0);
                let Some(dit) = cw::estimate_dit(&first) else { continue };
                for (cell, c) in cells[1..].iter_mut().zip(cs) {
                    let runs = cw::detect_keying(&audio, FS, k.tone_hz, (c / dit).clamp(5.0, 120.0));
                    *cell += character_error_rate(EXCHANGE, &cw::decode_runs(&runs)).min(1.0);
                }
            }
            for cell in cells {
                print!(" {:.1}% |", 100.0 * cell / SEEDS as f64);
            }
            println!();
        }
    }
}
