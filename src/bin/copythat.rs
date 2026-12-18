//! Command-line front end.

use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::process::ExitCode;

use copythat::io::wav;
use copythat::modes::cw;

const USAGE: &str = "\
usage:
  copythat encode cw <text> <out.wav> [--wpm N] [--tone HZ] [--rate HZ]
  copythat decode cw <in.wav> [--tone HZ]

defaults: 20 wpm, 700 Hz tone, 8000 Hz sample rate";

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
                ..cw::Keying::default()
            };
            let rate: f64 = option(&options, "rate", 8000.0)?;
            let audio = cw::synthesize(text, rate, &keying);
            let unknown: String = text
                .chars()
                .filter(|c| !c.is_whitespace() && cw::code_for(*c).is_none())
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
            let tone: f64 = option(&options, "tone", 700.0)?;
            let text = cw::decode(&audio.to_mono(), audio.format.sample_rate as f64, tone);
            println!("{text}");
            Ok(())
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
