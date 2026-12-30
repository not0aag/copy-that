//! How the Morse decoder copes with fading (QSB).
//!
//! ```console
//! cargo run --release --example morse_fading
//! ```
//!
//! The 50-character exchange at 20 wpm goes through `channel::fade`
//! (Rayleigh, unit mean power) at a set fade rate, then into half a second
//! of noise on each side, the noise set against the unfaded signal's power.
//! Each cell is the character error rate over 10 seeds.

use copythat::channel::{add_noise_for_power, fade, power};
use copythat::measure::character_error_rate;
use copythat::modes::cw::{self, Keying};

const FS: f64 = 8000.0;
const SEEDS: u64 = 10;
const EXCHANGE: &str = "VE3XYZ DE K1ABC UR RST 579 579 NAME ALEN QTH TORONTO";

fn main() {
    let k = Keying::default();
    let clean = cw::synthesize(EXCHANGE, FS, &k);
    let signal_power = power(&clean);
    let margin = vec![0.0f32; (0.5 * FS) as usize];
    let snrs = [20.0, 10.0, 0.0, -6.0];
    print!("| fading |");
    for snr in snrs {
        print!(" {snr} dB |");
    }
    println!("\n| --- |{}", " --- |".repeat(snrs.len()));
    for fade_hz in [0.0, 0.1, 0.5, 2.0] {
        print!(
            "| {} |",
            if fade_hz == 0.0 {
                "none".to_string()
            } else {
                format!("{fade_hz} Hz")
            }
        );
        for snr in snrs {
            let total: f64 = (0..SEEDS)
                .map(|seed| {
                    let mut signal = clean.clone();
                    if fade_hz > 0.0 {
                        fade(&mut signal, FS, fade_hz, 100 + seed);
                    }
                    let mut audio = margin.clone();
                    audio.extend(signal);
                    audio.extend(&margin);
                    add_noise_for_power(&mut audio, signal_power, FS, snr, 5000 + seed);
                    character_error_rate(EXCHANGE, &cw::decode(&audio, FS, k.tone_hz)).min(1.0)
                })
                .sum();
            print!(" {:.1}% |", 100.0 * total / SEEDS as f64);
        }
        println!();
    }
}
