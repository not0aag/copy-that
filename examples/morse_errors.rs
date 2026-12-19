//! Where the Morse decoder's errors come from as the SNR falls.
//!
//! ```console
//! cargo run --release --example morse_errors
//! ```
//!
//! Lines the detector's on/off runs up against the keying that was sent and
//! counts, per 100 sent marks, how each one went wrong:
//!
//! - missed: no detected mark overlaps it
//! - split: two or more detected marks overlap it
//! - long/short: one detected mark, but its length puts it on the wrong side
//!   of the dit/dah cut at two dits (measured with the true dit length, so
//!   the decoder's speed tracking is not part of this count)
//! - false: a detected mark where nothing was sent
//! - gap: two consecutive sent marks each found once, but the silence between
//!   them lands in the wrong class (element, character or word gap)
//!
//! The detector's runs first go through the same glitch filter the decoder
//! uses (runs shorter than a third of a dit merged away), so these are the
//! errors the decoder actually has to deal with. A detected mark counts as
//! overlapping a sent one when they share at least a third of a dit.

use copythat::channel::add_noise;
use copythat::modes::cw::{self, DEFAULT_BANDWIDTH_HZ, Keying};

const FS: f64 = 8000.0;
const SEEDS: u64 = 20;
const EXCHANGE: &str = "VE3XYZ DE K1ABC UR RST 579 579 NAME ALEN QTH TORONTO";

/// (start, end) in seconds of every key-down stretch.
fn intervals(runs: impl Iterator<Item = (bool, f64)>) -> Vec<(f64, f64)> {
    let mut t = 0.0;
    let mut out = Vec::new();
    for (on, len) in runs {
        if on {
            out.push((t, t + len));
        }
        t += len;
    }
    out
}

fn gap_class(units: f64) -> u8 {
    if units >= 5.0 {
        2
    } else if units >= 2.0 {
        1
    } else {
        0
    }
}

#[derive(Default)]
struct Tally {
    sent: usize,
    missed: usize,
    split: usize,
    long_short: usize,
    false_marks: usize,
    gap: usize,
}

fn main() {
    let k = Keying::default();
    let dit = k.dit_s();
    let sent = intervals(cw::key(EXCHANGE).iter().map(|s| (s.on, s.units as f64 * dit)));
    let clean = cw::synthesize(EXCHANGE, FS, &k);

    println!("per 100 sent marks, {SEEDS} seeds, Morse at 20 wpm");
    println!("| SNR | missed | split | long/short | false | gap |");
    println!("| --- | --- | --- | --- | --- | --- |");
    for snr in [-3.0, -4.0, -5.0, -6.0, -7.0] {
        let mut t = Tally::default();
        for seed in 0..SEEDS {
            let mut audio = clean.clone();
            add_noise(&mut audio, FS, snr, 1000 + seed);
            let runs = cw::detect_keying(&audio, FS, k.tone_hz, DEFAULT_BANDWIDTH_HZ);
            let runs = cw::merge_glitches(&runs, dit / 3.0);
            let found = intervals(runs.iter().map(|r| (r.on, r.seconds)));
            // A detected mark belongs to a sent one if they share at least a
            // third of a dit; a sliver of overlap from filter smear does not count.
            let shared = |a: &(f64, f64), b: &(f64, f64)| a.1.min(b.1) - a.0.max(b.0) >= dit / 3.0;
            let overlaps =
                |s: &(f64, f64)| -> Vec<usize> { (0..found.len()).filter(|&i| shared(&found[i], s)).collect() };
            let matched: Vec<Vec<usize>> = sent.iter().map(overlaps).collect();
            t.sent += sent.len();
            for (s, m) in sent.iter().zip(&matched) {
                match m.len() {
                    0 => t.missed += 1,
                    1 => {
                        let f = found[m[0]];
                        let (want_dah, got_dah) = (s.1 - s.0 > 2.0 * dit, f.1 - f.0 > 2.0 * dit);
                        if want_dah != got_dah {
                            t.long_short += 1;
                        }
                    }
                    _ => t.split += 1,
                }
            }
            t.false_marks += found.iter().filter(|f| !sent.iter().any(|s| shared(f, s))).count();
            for i in 1..sent.len() {
                if let ([a], [b]) = (matched[i - 1].as_slice(), matched[i].as_slice()) {
                    if a != b {
                        let want = gap_class((sent[i].0 - sent[i - 1].1) / dit);
                        let got = gap_class((found[*b].0 - found[*a].1) / dit);
                        if want != got {
                            t.gap += 1;
                        }
                    }
                }
            }
        }
        let per100 = |n: usize| 100.0 * n as f64 / t.sent as f64;
        println!(
            "| {snr} dB | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} |",
            per100(t.missed),
            per100(t.split),
            per100(t.long_short),
            per100(t.false_marks),
            per100(t.gap)
        );
    }
}
