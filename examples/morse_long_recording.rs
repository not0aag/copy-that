//! A message inside a long recording, the way a receiver left running hears
//! one: mostly noise, with the keying somewhere in the middle.
//!
//! ```console
//! cargo run --release --example morse_long_recording
//! ```
//!
//! "CQ CQ DE VE3XYZ K" (about 10 seconds at 20 wpm) is placed in the middle
//! of a recording of the given length, with noise throughout, its level set
//! against the message. Each cell is the character error rate over 10
//! seeds, capped at 100% per recording, so text decoded out of the noise
//! on either side counts against it.

use copythat::channel::{add_noise_for_power, power};
use copythat::measure::character_error_rate;
use copythat::modes::cw::{self, Keying};

const FS: f64 = 8000.0;
const SEEDS: u64 = 10;
const TEXT: &str = "CQ CQ DE VE3XYZ K";

fn main() {
    let k = Keying::default();
    let message = cw::synthesize(TEXT, FS, &k);
    let message_s = message.len() as f64 / FS;
    let lengths = [message_s + 1.0, 30.0, 60.0, 120.0];
    print!("| SNR |");
    for s in lengths {
        print!(" {s:.0} s |");
    }
    println!("\n| --- |{}", " --- |".repeat(lengths.len()));
    for snr in [10.0, 0.0, -6.0] {
        print!("| {snr} dB |");
        for total in lengths {
            let cer: f64 = (0..SEEDS)
                .map(|seed| {
                    let mut audio = vec![0.0f32; (total * FS) as usize];
                    let start = (audio.len() - message.len()) / 2;
                    audio[start..start + message.len()].copy_from_slice(&message);
                    add_noise_for_power(&mut audio, power(&message), FS, snr, 900 + seed);
                    character_error_rate(TEXT, &cw::decode(&audio, FS, k.tone_hz)).min(1.0)
                })
                .sum();
            print!(" {:.1}% |", 100.0 * cer / SEEDS as f64);
        }
        println!();
    }
}
