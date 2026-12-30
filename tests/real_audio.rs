//! Recordings from real receivers are not the clean 8 kHz test signal: they
//! come at sound-card rates, sit on a DC offset, clip when the gain is up and
//! use a few bits when it is down. The Morse decoder should not care.

use copythat::channel::on_air;
use copythat::modes::cw::{self, Keying};

const TEXT: &str = "CQ DE VE3XYZ K";

fn heard(sample_rate: f64) -> Vec<f32> {
    let k = Keying::default();
    on_air(&cw::synthesize(TEXT, sample_rate, &k), 0.5, sample_rate, -6.0, 3)
}

#[test]
fn decodes_at_sound_card_rates() {
    for fs in [8000.0, 11025.0, 12000.0, 22050.0, 44100.0, 48000.0] {
        assert_eq!(cw::decode(&heard(fs), fs, 700.0), TEXT, "{fs} Hz");
    }
}

#[test]
fn ignores_a_dc_offset() {
    let fs = 48000.0;
    let offset: Vec<f32> = heard(fs).iter().map(|x| x + 0.3).collect();
    assert_eq!(cw::decode(&offset, fs, 700.0), TEXT);
}

#[test]
fn copies_through_hard_clipping() {
    // Gain far too high: most of the noise and all of the tone flattened
    // against full scale.
    let fs = 44100.0;
    let clipped: Vec<f32> = heard(fs).iter().map(|x| (x * 8.0).clamp(-1.0, 1.0)).collect();
    assert_eq!(cw::decode(&clipped, fs, 700.0), TEXT);
}

#[test]
fn copies_a_recording_made_with_the_gain_far_down() {
    // Scaled down 60 dB and rounded to 16-bit steps, so the noise spans only
    // a few levels.
    let fs = 8000.0;
    let quiet: Vec<f32> = heard(fs)
        .iter()
        .map(|x| (x * 0.001 * 32768.0).round() / 32768.0)
        .collect();
    assert_eq!(cw::decode(&quiet, fs, 700.0), TEXT);
}
