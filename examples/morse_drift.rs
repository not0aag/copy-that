//! How the Morse decoder copes with a transmitter that drifts.
//!
//! ```console
//! cargo run --release --example morse_drift
//! ```
//!
//! The 50-character exchange at 20 wpm, its tone sliding at a set rate from
//! 700 Hz, inside half a second of noise on each side. Each cell is the
//! character error rate over 10 seeds, decoded two ways: as `cw::decode`
//! does it, following the tone with `track_tone`, and with the same two
//! passes held at the tone found for the whole recording.

use copythat::channel::on_air;
use copythat::measure::character_error_rate;
use copythat::modes::cw::{self, DEFAULT_BANDWIDTH_HZ, Keying, MATCHED_BANDWIDTH_DITS};

const FS: f64 = 8000.0;
const SEEDS: u64 = 10;
const EXCHANGE: &str = "VE3XYZ DE K1ABC UR RST 579 579 NAME ALEN QTH TORONTO";

/// The two passes without tracking: both at one tone.
fn decode_fixed(audio: &[f32], tone: f64) -> String {
    let first = cw::detect_keying(audio, FS, tone, DEFAULT_BANDWIDTH_HZ);
    let Some(dit) = cw::estimate_dit(&first) else {
        return String::new();
    };
    cw::decode_runs(&cw::detect_keying(
        audio,
        FS,
        tone,
        (MATCHED_BANDWIDTH_DITS / dit).clamp(5.0, 120.0),
    ))
}

fn main() {
    let snrs = [0.0, -6.0, -9.0];
    print!("| drift | over the message |");
    for snr in snrs {
        print!(" {snr} dB tracked | {snr} dB fixed |");
    }
    println!("\n| --- | --- |{}", " --- | --- |".repeat(snrs.len()));
    for drift in [0.0, 0.5, 1.0, 2.0, 4.0] {
        let k = Keying {
            drift_hz_per_s: drift,
            ..Keying::default()
        };
        let clean = cw::synthesize(EXCHANGE, FS, &k);
        print!("| {drift} Hz/s | {:.0} Hz |", drift * clean.len() as f64 / FS);
        for snr in snrs {
            let (mut tracked, mut fixed) = (0.0, 0.0);
            for seed in 0..SEEDS {
                let audio = on_air(&clean, 0.5, FS, snr, 4000 + seed);
                let tone = cw::find_tone(&audio, FS, 200.0, 2500.0).expect("long enough");
                tracked += character_error_rate(EXCHANGE, &cw::decode(&audio, FS, tone)).min(1.0);
                fixed += character_error_rate(EXCHANGE, &decode_fixed(&audio, tone)).min(1.0);
            }
            print!(
                " {:.1}% | {:.1}% |",
                100.0 * tracked / SEEDS as f64,
                100.0 * fixed / SEEDS as f64
            );
        }
        println!();
    }
}
