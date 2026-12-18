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
}
