//! Scoring decoded output against what was sent.

/// Levenshtein distance between two strings, counted in characters.
pub fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut row = vec![0; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let substitute = prev[j] + usize::from(ca != cb);
            row[j + 1] = substitute.min(prev[j + 1] + 1).min(row[j] + 1);
        }
        std::mem::swap(&mut prev, &mut row);
    }
    prev[b.len()]
}

/// Character error rate: edits needed to turn `decoded` into `sent`, per
/// character sent. Insertions count, so the rate can exceed 1 when a decoder
/// prints garbage from noise.
pub fn character_error_rate(sent: &str, decoded: &str) -> f64 {
    let n = sent.chars().count();
    if n == 0 {
        return if decoded.is_empty() { 0.0 } else { 1.0 };
    }
    edit_distance(sent, decoded) as f64 / n as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classic_examples() {
        assert_eq!(edit_distance("kitten", "sitting"), 3);
        assert_eq!(edit_distance("", "abc"), 3);
        assert_eq!(edit_distance("same", "same"), 0);
        assert_eq!(edit_distance("CQ DE", "CQ BE"), 1);
    }

    #[test]
    fn rate_is_per_character_sent() {
        assert_eq!(character_error_rate("ABCD", "ABXD"), 0.25);
        assert_eq!(character_error_rate("AB", "ABABAB"), 2.0);
        assert_eq!(character_error_rate("", ""), 0.0);
    }
}
