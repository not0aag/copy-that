//! Command-line front end.

use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::process::ExitCode;

use copythat::dsp::spectrogram::Spectrogram;
use copythat::dsp::window::Window;
use copythat::io::wav;
use copythat::modes::cw;
use copythat::picture::colormap::Colormap;
use copythat::picture::waterfall::{self, Levels};

const USAGE: &str = "\
usage:
  copythat encode cw <text> <out.wav> [--wpm N] [--farnsworth N] [--tone HZ] [--rate HZ]
  copythat decode cw <in.wav> [--tone HZ]   (without --tone, finds the strongest tone)
  copythat waterfall <in.wav> <out.png> [--from HZ] [--to HZ] [--fft N]

defaults: 20 wpm, 700 Hz tone, 8000 Hz sample rate;
waterfall from 0 to 3000 Hz with a 1024-point FFT, a row every quarter frame";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("copythat: {msg}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let Args { positional, options } = Args::parse(args)?;
    match positional.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["encode", "cw", text, out] => {
            let keying = cw::Keying {
                wpm: option(&options, "wpm", 20.0)?,
                tone_hz: option(&options, "tone", 700.0)?,
                farnsworth_wpm: if options.iter().any(|(k, _)| k == "farnsworth") {
                    Some(option(&options, "farnsworth", 0.0)?)
                } else {
                    None
                },
                ..cw::Keying::default()
            };
            let rate: f64 = option(&options, "rate", 8000.0)?;
            let audio = cw::synthesize(text, rate, &keying);
            let unknown: String = text
                .chars()
                .filter(|c| !c.is_whitespace() && *c != '<' && *c != '>' && cw::code_for(*c).is_none())
                .collect();
            if !unknown.is_empty() {
                eprintln!("copythat: no Morse code for {unknown:?}, skipped");
            }
            // Leave headroom: a full-scale tone clips once a receiver adds noise.
            let scaled: Vec<f32> = audio.iter().map(|s| 0.5 * s).collect();
            let file = File::create(out).map_err(|e| format!("{out}: {e}"))?;
            wav::write_mono(BufWriter::new(file), rate as u32, &scaled).map_err(|e| format!("{out}: {e}"))
        }
        ["decode", "cw", input] => {
            let file = File::open(input).map_err(|e| format!("{input}: {e}"))?;
            let audio = wav::read(BufReader::new(file)).map_err(|e| format!("{input}: {e}"))?;
            let samples = audio.to_mono();
            let rate = audio.format.sample_rate as f64;
            let tone = if options.iter().any(|(k, _)| k == "tone") {
                option(&options, "tone", 700.0)?
            } else {
                cw::find_tone(&samples, rate, 200.0, 2500.0_f64.min(rate / 2.0 - 100.0))
                    .ok_or_else(|| format!("{input}: too short to find a tone; give --tone"))?
            };
            let text = cw::decode(&samples, rate, tone);
            if text.is_empty() && !cw::signal_present(&samples, rate, tone) {
                eprintln!("copythat: no signal stands out of the noise near {tone:.0} Hz");
            }
            println!("{text}");
            Ok(())
        }
        ["waterfall", input, out] => {
            let file = File::open(input).map_err(|e| format!("{input}: {e}"))?;
            let audio = wav::read(BufReader::new(file)).map_err(|e| format!("{input}: {e}"))?;
            let rate = audio.format.sample_rate as f64;
            let size = option(&options, "fft", 1024.0)? as usize;
            if !size.is_power_of_two() || size < 16 {
                return Err(format!("--fft {size}: expected a power of two, 16 or more"));
            }
            let spectrogram = Spectrogram::new(size, size / 4, Window::BlackmanHarris);
            let frames = spectrogram.frames(&audio.to_mono());
            if frames.is_empty() {
                return Err(format!("{input}: shorter than one {size}-point frame"));
            }
            let bin = spectrogram.bin_hz(rate);
            let from = (option_or_zero(&options, "from", 0.0)? / bin).floor() as usize;
            let to = ((option(&options, "to", 3000.0)? / bin).ceil() as usize).min(spectrogram.bins());
            if from >= to {
                return Err("--from must be below --to".to_string());
            }
            let levels = Levels::auto(&frames, from..to);
            let picture = waterfall::render(&frames, from..to, levels, Colormap::Waterfall);
            let file = File::create(out).map_err(|e| format!("{out}: {e}"))?;
            picture
                .write_png(&mut BufWriter::new(file))
                .map_err(|e| format!("{out}: {e}"))
        }
        _ => Err(USAGE.to_string()),
    }
}

/// Positional arguments and `--name value` pairs.
struct Args {
    positional: Vec<String>,
    options: Vec<(String, String)>,
}

impl Args {
    fn parse(args: &[String]) -> Result<Args, String> {
        let mut positional = Vec::new();
        let mut options = Vec::new();
        let mut it = args.iter();
        while let Some(a) = it.next() {
            if let Some(name) = a.strip_prefix("--") {
                let value = it.next().ok_or_else(|| format!("--{name} needs a value"))?;
                options.push((name.to_string(), value.clone()));
            } else {
                positional.push(a.clone());
            }
        }
        Ok(Args { positional, options })
    }
}

fn option(options: &[(String, String)], name: &str, default: f64) -> Result<f64, String> {
    match options.iter().rev().find(|(k, _)| k == name) {
        None => Ok(default),
        Some((_, v)) => v
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite() && *x > 0.0)
            .ok_or_else(|| format!("--{name} {v}: expected a positive number")),
    }
}

/// Like `option`, but zero is allowed (a frequency range can start at DC).
fn option_or_zero(options: &[(String, String)], name: &str, default: f64) -> Result<f64, String> {
    match options.iter().rev().find(|(k, _)| k == name) {
        Some((_, v)) if v.parse::<f64>() == Ok(0.0) => Ok(0.0),
        _ => option(options, name, default),
    }
}
