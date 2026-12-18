//! Morse code (CW, "continuous wave").
//!
//! Timing follows ITU-R M.1677-1: a dah is three dits, the gap inside a
//! character is one dit, between characters three, between words seven.

/// Characters and their codes from ITU-R M.1677-1, Part I, plus the few
/// punctuation marks amateurs use daily that the ITU table also lists.
const TABLE: &[(char, &str)] = &[
    ('A', ".-"),
    ('B', "-..."),
    ('C', "-.-."),
    ('D', "-.."),
    ('E', "."),
    ('F', "..-."),
    ('G', "--."),
    ('H', "...."),
    ('I', ".."),
    ('J', ".---"),
    ('K', "-.-"),
    ('L', ".-.."),
    ('M', "--"),
    ('N', "-."),
    ('O', "---"),
    ('P', ".--."),
    ('Q', "--.-"),
    ('R', ".-."),
    ('S', "..."),
    ('T', "-"),
    ('U', "..-"),
    ('V', "...-"),
    ('W', ".--"),
    ('X', "-..-"),
    ('Y', "-.--"),
    ('Z', "--.."),
    ('1', ".----"),
    ('2', "..---"),
    ('3', "...--"),
    ('4', "....-"),
    ('5', "....."),
    ('6', "-...."),
    ('7', "--..."),
    ('8', "---.."),
    ('9', "----."),
    ('0', "-----"),
    ('.', ".-.-.-"),
    (',', "--..--"),
    (':', "---..."),
    ('?', "..--.."),
    ('\'', ".----."),
    ('-', "-....-"),
    ('/', "-..-."),
    ('(', "-.--."),
    (')', "-.--.-"),
    ('"', ".-..-."),
    ('=', "-...-"),
    ('+', ".-.-."),
    ('@', ".--.-."),
];

/// Dot-dash pattern for a character, case-insensitive.
pub fn code_for(c: char) -> Option<&'static str> {
    let c = c.to_ascii_uppercase();
    TABLE.iter().find(|(k, _)| *k == c).map(|(_, v)| *v)
}

/// Character for a dot-dash pattern.
pub fn char_for(code: &str) -> Option<char> {
    TABLE.iter().find(|(_, v)| *v == code).map(|(k, _)| *k)
}

/// A stretch of key-down or key-up time, in dit units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    /// Key down (tone on).
    pub on: bool,
    /// Length in dits.
    pub units: u32,
}

/// Turns text into keying, in dit units.
///
/// Runs of whitespace become one word gap; characters with no Morse code are
/// dropped, and the caller can check [`code_for`] first if that matters. The
/// result starts and ends key-down.
pub fn key(text: &str) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    let mut gap = 0;
    for c in text.chars() {
        if c.is_whitespace() {
            if !spans.is_empty() {
                gap = 7;
            }
            continue;
        }
        let Some(code) = code_for(c) else { continue };
        if gap == 0 && !spans.is_empty() {
            gap = 3;
        }
        for (i, sym) in code.chars().enumerate() {
            let pause = if i == 0 { gap } else { 1 };
            if pause > 0 {
                spans.push(Span {
                    on: false,
                    units: pause,
                });
            }
            spans.push(Span {
                on: true,
                units: if sym == '-' { 3 } else { 1 },
            });
        }
        gap = 0;
    }
    spans
}

/// How a Morse signal is sent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keying {
    /// Words per minute, by the PARIS standard (a dit lasts 1.2/wpm seconds).
    pub wpm: f64,
    /// Audio tone frequency in hertz.
    pub tone_hz: f64,
    /// Rise and fall time of each element in seconds. A hard on/off key
    /// splatters sidebands across the band (the "key clicks" operators
    /// complain about); 5 ms raised-cosine edges are what most transmitters
    /// use.
    pub rise_s: f64,
}

impl Default for Keying {
    fn default() -> Self {
        Keying {
            wpm: 20.0,
            tone_hz: 700.0,
            rise_s: 0.005,
        }
    }
}

impl Keying {
    /// Length of one dit in seconds.
    pub fn dit_s(&self) -> f64 {
        1.2 / self.wpm
    }
}

/// Synthesises keyed audio for `text`, unit amplitude while key-down. The
/// buffer ends once the last element has faded out.
pub fn synthesize(text: &str, sample_rate: f64, keying: &Keying) -> Vec<f32> {
    let dit = keying.dit_s() * sample_rate;
    let rise = (keying.rise_s * sample_rate).max(1.0);
    // Build the key envelope at sample resolution, then shape each edge.
    let mut gate: Vec<bool> = Vec::new();
    let mut t = 0.0;
    for span in key(text) {
        let end = t + span.units as f64 * dit;
        let n = end.round() as usize - t.round() as usize;
        gate.extend(std::iter::repeat_n(span.on, n));
        t = end;
    }
    // Leave room after the last element for its fall. Cutting the buffer at
    // full amplitude puts a step at the very end, and that one step alone
    // spreads energy across the whole band.
    gate.extend(std::iter::repeat_n(false, rise.ceil() as usize));
    let shape = raised_cosine_edges(&gate, rise);
    let mut osc = crate::dsp::oscillator::Oscillator::new(sample_rate, keying.tone_hz);
    shape.iter().map(|&a| a as f32 * osc.next_sample()).collect()
}

/// Turns an on/off gate into an amplitude envelope with raised-cosine ramps
/// of `rise` samples, starting at each transition. Each element keeps its
/// full length; the ramp eats into the following gap, the way a real
/// transmitter's shaping network behaves.
fn raised_cosine_edges(gate: &[bool], rise: f64) -> Vec<f64> {
    let mut out = vec![0.0; gate.len()];
    let mut level: f64 = 0.0;
    let mut since = f64::INFINITY;
    let mut from: f64 = 0.0;
    let mut prev = false;
    for (i, &on) in gate.iter().enumerate() {
        if on != prev {
            since = 0.0;
            from = level;
            prev = on;
        }
        let target = if on { 1.0 } else { 0.0 };
        level = if since < rise {
            let x = (since + 1.0) / rise;
            from + (target - from) * 0.5 * (1.0 - (std::f64::consts::PI * x.min(1.0)).cos())
        } else {
            target
        };
        out[i] = level;
        since += 1.0;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_has_no_duplicate_codes() {
        for (i, (a, ca)) in TABLE.iter().enumerate() {
            for (b, cb) in &TABLE[i + 1..] {
                assert!(ca != cb, "{a} and {b} share {ca}");
            }
        }
    }

    #[test]
    fn paris_is_fifty_units_with_its_word_gap() {
        // "PARIS " is the standard word for words-per-minute: 50 dits.
        let spans = key("PARIS");
        let body: u32 = spans.iter().map(|s| s.units).sum();
        assert_eq!(body + 7, 50);
    }

    #[test]
    fn gaps_follow_the_itu_ratios() {
        let spans = key("EE T");
        let want = [(true, 1), (false, 3), (true, 1), (false, 7), (true, 3)];
        let got: Vec<(bool, u32)> = spans.iter().map(|s| (s.on, s.units)).collect();
        assert_eq!(got, want);
    }

    #[test]
    fn lookups_are_case_insensitive_and_reversible() {
        assert_eq!(code_for('q'), Some("--.-"));
        assert_eq!(char_for("--.-"), Some('Q'));
        assert_eq!(code_for('#'), None);
    }

    #[test]
    fn length_matches_the_paris_timing() {
        let fs = 8000.0;
        let audio = synthesize("PARIS", fs, &Keying::default());
        // 43 dits of keying at 60 ms each, then the 5 ms fall of the last one.
        assert_eq!(audio.len(), (43.0 * 0.06 * fs) as usize + 40);
    }

    #[test]
    fn shaped_keying_has_far_less_splatter_than_hard_keying() {
        use crate::dsp::goertzel::Goertzel;
        let fs = 8000.0;
        let soft = synthesize("TEST DE VE3", fs, &Keying::default());
        let hard = synthesize(
            "TEST DE VE3",
            fs,
            &Keying {
                rise_s: 0.0,
                ..Keying::default()
            },
        );
        // Energy from 300 to 600 Hz off the carrier, where a neighbouring QSO
        // would be. Summed over many frequencies: element lengths are whole
        // numbers of tone cycles, so a single probe can land on a null.
        let band = |x: &[f32], from: f64| -> f64 {
            (0..60)
                .map(|k| {
                    let mut g = Goertzel::new(fs, from + 5.3 * k as f64);
                    x.iter().for_each(|&v| g.push(v as f64));
                    g.power()
                })
                .sum()
        };
        let near_db = 10.0 * (band(&hard, 1000.0) / band(&soft, 1000.0)).log10();
        assert!(near_db > 20.0, "only {near_db:.1} dB less splatter 300 Hz out");
        // Further out the shaped edges fall off much faster than hard ones.
        let far_db = 10.0 * (band(&hard, 1400.0) / band(&soft, 1400.0)).log10();
        assert!(far_db > 30.0, "only {far_db:.1} dB less splatter 700 Hz out");
    }

    #[test]
    fn amplitude_never_exceeds_one() {
        let audio = synthesize(
            "EISH5",
            8000.0,
            &Keying {
                wpm: 40.0,
                ..Keying::default()
            },
        );
        assert!(audio.iter().all(|s| s.abs() <= 1.0));
    }
}
