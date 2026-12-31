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

/// Procedure signals in everyday use whose code is not also a character.
/// (AR, BT and KN share their codes with `+`, `=` and `(`, which is how the
/// ITU table writes them.)
const PROSIGNS: &[(&str, &str)] = &[
    ("SK", "...-.-"),
    ("AS", ".-..."),
    ("KA", "-.-.-"),
    ("VE", "...-."),
    ("BK", "-...-.-"),
    ("CL", "-.-..-.."),
    ("HH", "........"),
    ("SOS", "...---..."),
];

/// How the decoder writes a symbol: its character, a prosign in angle
/// brackets such as `<SK>`, or `*` for a pattern that is neither.
pub fn text_for(code: &str) -> String {
    match char_for(code) {
        Some(c) => c.to_string(),
        None => PROSIGNS
            .iter()
            .find(|(_, v)| *v == code)
            .map_or_else(|| "*".to_string(), |(name, _)| format!("<{name}>")),
    }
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
    for token in tokens(text) {
        let Some(code) = token else {
            if !spans.is_empty() {
                gap = 7;
            }
            continue;
        };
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

/// Splits text into the codes to send, one per character, with `None` for
/// each run of whitespace. Letters between angle brackets are a prosign and
/// run together with no gap between them: `<SK>` is S and K keyed as one
/// symbol, `...-.-`. Characters with no code are dropped, and so are angle
/// brackets that do not close.
fn tokens(text: &str) -> Vec<Option<String>> {
    let mut out: Vec<Option<String>> = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            if out.last().is_some_and(|t| t.is_some()) {
                out.push(None);
            }
            continue;
        }
        if c == '<' {
            let inner: String = chars.clone().take_while(|&d| d != '>').collect();
            let closed = chars.clone().nth(inner.chars().count()) == Some('>');
            if closed && !inner.is_empty() {
                let code: String = inner.chars().filter_map(code_for).collect();
                if !code.is_empty() {
                    out.push(Some(code));
                }
                for _ in 0..=inner.chars().count() {
                    chars.next();
                }
            }
            continue;
        }
        if let Some(code) = code_for(c) {
            out.push(Some(code.to_string()));
        }
    }
    if out.last() == Some(&None) {
        out.pop();
    }
    out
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
    /// Farnsworth spacing: characters keep the speed set by `wpm`, and the
    /// gaps between characters and words stretch so the whole message comes
    /// out at this slower overall speed. Learners are taught this way so
    /// that each letter keeps the sound it will have at full speed. `None`,
    /// or a value not below `wpm`, means standard spacing.
    pub farnsworth_wpm: Option<f64>,
    /// Transmitter drift in hertz per second: the tone starts at `tone_hz`
    /// and slides at this rate. Old valve rigs and cheap crystal-less kits
    /// drift as they warm up, and the receiving end has to follow.
    pub drift_hz_per_s: f64,
}

impl Default for Keying {
    fn default() -> Self {
        Keying {
            wpm: 20.0,
            tone_hz: 700.0,
            rise_s: 0.005,
            farnsworth_wpm: None,
            drift_hz_per_s: 0.0,
        }
    }
}

impl Keying {
    /// Length of one dit in seconds.
    pub fn dit_s(&self) -> f64 {
        1.2 / self.wpm
    }

    /// Length in seconds of a gap of `units` dits as sent: unchanged inside a
    /// character, stretched between characters (3) and words (7) when
    /// Farnsworth spacing is on.
    ///
    /// The stretch is the ARRL's: "PARIS " is 31 dits of characters and
    /// element gaps plus 19 dits of character and word gaps, so to send it in
    /// 60/s seconds at character speed c the 19 gap dits share
    /// (60c - 37.2s) / (sc) seconds.
    pub fn gap_s(&self, units: u32) -> f64 {
        match self.farnsworth_wpm {
            Some(s) if s < self.wpm && (units == 3 || units == 7) => {
                let c = self.wpm;
                let spread = (60.0 * c - 37.2 * s) / (s * c);
                units as f64 * spread / 19.0
            }
            _ => units as f64 * self.dit_s(),
        }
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
        let len = if span.on {
            span.units as f64 * dit
        } else {
            keying.gap_s(span.units) * sample_rate
        };
        let end = t + len;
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
    let slide = keying.drift_hz_per_s / sample_rate;
    shape
        .iter()
        .enumerate()
        .map(|(n, &a)| {
            if slide != 0.0 {
                osc.set_frequency(keying.tone_hz + slide * n as f64);
            }
            a as f32 * osc.next_sample()
        })
        .collect()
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

/// A measured stretch of tone or silence in received audio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Run {
    /// Tone present.
    pub on: bool,
    /// Length in seconds.
    pub seconds: f64,
}

/// Frame length of the detector in seconds. 1 ms resolves a 60 wpm dit
/// (20 ms) into twenty frames.
const FRAME_S: f64 = 0.001;

/// Finds where a tone at `tone_hz` is keyed on and off.
///
/// The audio is mixed down so the tone sits at 0 Hz and low-pass filtered,
/// and its magnitude is compared against a threshold halfway between the
/// tracked noise floor and the tracked tone level, with hysteresis so noise
/// riding on an edge does not split one element into several.
///
/// The low-pass is a Kaiser design with its half-amplitude point at
/// `bandwidth_hz`: flat to half of that, 60 dB down from one and a half
/// times it. A narrower bandwidth rejects more noise and more of the
/// neighbouring signals but blurs fast keying.
pub fn detect_keying(samples: &[f32], sample_rate: f64, tone_hz: f64, bandwidth_hz: f64) -> Vec<Run> {
    detect_keying_along(samples, sample_rate, &[(0.0, tone_hz)], bandwidth_hz)
}

/// [`detect_keying`] for a tone that moves: `track` gives the tone at
/// points in time, as (seconds, hertz) in time order, such as
/// [`track_tone`] returns. The mixer follows straight lines between the
/// points and holds the end values beyond them.
///
/// # Panics
///
/// If `track` is empty.
pub fn detect_keying_along(samples: &[f32], sample_rate: f64, track: &[(f64, f64)], bandwidth_hz: f64) -> Vec<Run> {
    use crate::dsp::fir::{Fir, kaiser_lowpass};
    use crate::dsp::oscillator::Oscillator;

    // Mix down, then drop to about 1 kHz (one sample per 1 ms frame) before
    // the narrow filter. A 20 Hz-wide Kaiser transition at 8 kHz needs over a
    // thousand taps; at 1 kHz it needs a hundred or so.
    let step = ((FRAME_S * sample_rate).round() as usize).max(1);
    let slow_rate = sample_rate / step as f64;
    let frame_s = step as f64 / sample_rate;
    let anti_alias = kaiser_lowpass(sample_rate, 2.0 * bandwidth_hz, 0.45 * slow_rate, 60.0);
    let narrow = kaiser_lowpass(slow_rate, 0.5 * bandwidth_hz, 1.5 * bandwidth_hz, 60.0);
    assert!(!track.is_empty(), "a tone track needs at least one point");
    let mut lo = Oscillator::new(sample_rate, track[0].1);
    let mut segment = 0;
    let (mut ai, mut aq) = (Fir::new(anti_alias.clone()), Fir::new(anti_alias));
    let (mut ni, mut nq) = (Fir::new(narrow.clone()), Fir::new(narrow));
    // Total delay, in output frames, rounded to the nearest frame.
    let delay = ((ai.group_delay() as f64 / step as f64) + ni.group_delay() as f64).round() as usize;
    let flush = (delay + 1) * step;

    let mut mags = Vec::with_capacity(samples.len() / step + 1);
    let mut produced = 0;
    for (n, &x) in samples.iter().chain(std::iter::repeat_n(&0.0, flush)).enumerate() {
        if track.len() > 1 {
            let t = n as f64 / sample_rate;
            while segment + 2 < track.len() && track[segment + 1].0 <= t {
                segment += 1;
            }
            let ((t0, f0), (t1, f1)) = (track[segment], track[segment + 1]);
            let along = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
            lo.set_frequency(f0 + along * (f1 - f0));
        }
        let (c, s) = lo.next_iq();
        ai.push(x as f64 * c);
        aq.push(-(x as f64) * s);
        if (n + 1) % step != 0 {
            continue;
        }
        let i = ni.process(ai.output());
        let q = nq.process(aq.output());
        produced += 1;
        if produced > delay && mags.len() < samples.len().div_ceil(step) {
            mags.push((i * i + q * q).sqrt());
        }
    }
    threshold_runs(&mags, frame_s)
}

/// Splits a magnitude track into on/off runs. Signal and noise levels are
/// tracked separately: each frame nudges whichever estimate it is closer to.
/// The level of the tone near each frame: the 80th percentile of the
/// magnitudes within a second either side, worked out every 100 ms and
/// interpolated between. Keying fills about half the time, so this sits on
/// the marks while the signal is there, and it follows a fade down where a
/// level that only moves while the key is down would stay at the last peak.
fn local_level(mags: &[f64], frame_s: f64) -> Vec<f64> {
    const HALF_S: f64 = 1.0;
    const PERCENTILE: f64 = 0.8;
    let half = (HALF_S / frame_s) as usize;
    let step = ((0.1 / frame_s) as usize).max(1);
    let mut grid: Vec<(usize, f64)> = Vec::new();
    let mut window = Vec::new();
    let mut centre: usize = 0;
    loop {
        window.clear();
        window.extend_from_slice(&mags[centre.saturating_sub(half)..(centre + half + 1).min(mags.len())]);
        let rank = ((window.len() - 1) as f64 * PERCENTILE) as usize;
        let (_, level, _) = window.select_nth_unstable_by(rank, f64::total_cmp);
        grid.push((centre, *level));
        if centre + 1 >= mags.len() {
            break;
        }
        centre = (centre + step).min(mags.len() - 1);
    }
    let mut out = Vec::with_capacity(mags.len());
    for pair in grid.windows(2) {
        let ((c0, v0), (c1, v1)) = (pair[0], pair[1]);
        out.extend((c0..c1).map(|k| v0 + (v1 - v0) * (k - c0) as f64 / (c1 - c0) as f64));
    }
    out.push(grid[grid.len() - 1].1);
    out
}

/// The level of the tone right around each frame, quick enough to follow a
/// fade between one character and the next.
///
/// The magnitudes are averaged over 10 ms, then followed forwards and
/// backwards by a peak follower that jumps up at once and falls back with a
/// 150 ms time constant; each frame takes the higher of the two. Inside a
/// mark, and between marks a few dits apart, both sit on the marks. Inside
/// a fade both have fallen to the faded marks within a fraction of a second.
fn following_level(mags: &[f64], frame_s: f64) -> Vec<f64> {
    const AVERAGE_S: f64 = 0.01;
    const RELEASE_S: f64 = 0.15;
    let width = ((AVERAGE_S / frame_s) as usize).max(1);
    let mut sum = 0.0;
    let averaged: Vec<f64> = (0..mags.len())
        .map(|k| {
            sum += mags[k];
            if k >= width {
                sum -= mags[k - width];
            }
            sum / width.min(k + 1) as f64
        })
        .collect();
    let release = (-frame_s / RELEASE_S).exp();
    let mut level = vec![0.0; mags.len()];
    let mut peak = 0.0f64;
    for (k, &a) in averaged.iter().enumerate() {
        peak = a.max(peak * release);
        level[k] = peak;
    }
    let mut peak = 0.0f64;
    for (k, &a) in averaged.iter().enumerate().rev() {
        peak = a.max(peak * release);
        level[k] = level[k].max(peak);
    }
    level
}

fn threshold_runs(mags: &[f64], frame_s: f64) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    if mags.is_empty() {
        return runs;
    }
    // Start from the means of the two groups of frames (two-means, seeded at
    // the 10th and 90th percentiles), not the extremes: a single noise spike
    // would set the tone level far too high and the first characters would
    // be lost while it decays. The 90th percentile alone also sits above the
    // typical mark, so at low SNR the first dit after a quiet stretch could
    // fail to reach the threshold.
    let mut sorted = mags.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let (mut low, mut high) = (sorted[sorted.len() / 10], sorted[sorted.len() * 9 / 10]);
    for _ in 0..10 {
        let split = sorted.partition_point(|&m| m < 0.5 * (low + high));
        if split == 0 || split == sorted.len() {
            break;
        }
        low = sorted[..split].iter().sum::<f64>() / split as f64;
        high = sorted[split..].iter().sum::<f64>() / (sorted.len() - split) as f64;
    }
    // The tone level used is the lowest of three: the tracked one; the
    // local one, which is steadier in heavy noise; and the following one,
    // which keeps up with a fade. Each lower level is held at a quarter of
    // the tracked level, or on a clean recording the threshold would sink
    // into the filter's ringing. The local level is also held at 2.5 times
    // the tracked noise level. The following level comes from 10 ms
    // averages, whose peaks in noise alone stand higher, so it is held at 3
    // times the noise as estimated from the 20th percentile of all frames:
    // for noise alone (Rayleigh magnitudes) the mean is 1.876 times that.
    let local = local_level(mags, frame_s);
    let following = following_level(mags, frame_s);
    let noise = 1.876 * sorted[sorted.len() / 5];
    let mut tracked = high;
    let mut on = false;
    for ((&m, &near), &quick) in mags.iter().zip(&local).zip(&following) {
        let high = tracked
            .min(near.max(2.5 * low).max(0.25 * tracked))
            .min(quick.max(3.0 * noise).max(0.25 * tracked));
        let mid = 0.5 * (high + low);
        let hysteresis = 0.1 * (high - low);
        if on && m < mid - hysteresis {
            on = false;
        } else if !on && m > mid + hysteresis {
            on = true;
        }
        if on {
            tracked += 0.01 * (m - tracked);
        } else {
            low += 0.01 * (m - low);
        }
        match runs.last_mut() {
            Some(r) if r.on == on => r.seconds += frame_s,
            _ => runs.push(Run { on, seconds: frame_s }),
        }
    }
    runs
}

/// Turns measured runs back into text.
///
/// The dit length is not known in advance and drifts as a person sends. It
/// is tracked twice, forwards and backwards through the message, and each
/// element is read with whichever estimate has already settled at that
/// point, so a change of speed costs no characters on either side of it,
/// and neither do the first few characters of a message.
/// Marks shorter than a third of a dit are treated as noise and merged into
/// the gap around them.
///
/// A message made only of dahs (or only of dits) is ambiguous on its own:
/// "TTT" and "EEE" key the same rhythm at different speeds. Such input is
/// read as dits.
pub fn decode_runs(runs: &[Run]) -> String {
    let Some((dit, runs)) = clean_runs(runs) else {
        return String::new();
    };
    let runs = &runs[runs.iter().position(|r| r.on).unwrap_or(runs.len())..];

    // Track the speed forwards and backwards. Each pass is only behind where
    // the speed has just changed, and the two are behind on opposite sides
    // of a change, so for every run one of them has already settled.
    let forward = track(runs.iter(), dit);
    let mut backward = track(runs.iter().rev(), dit);
    backward.reverse();
    let chosen = combine(runs, &forward, &backward);
    let word_gap = word_gap_units(runs, &chosen);

    let mut text = String::new();
    let mut symbol = String::new();
    let flush = |symbol: &mut String, text: &mut String| {
        if !symbol.is_empty() {
            text.push_str(&text_for(symbol));
            symbol.clear();
        }
    };
    for (r, dit) in runs.iter().zip(chosen) {
        let units = r.seconds / dit;
        if r.on {
            symbol.push(if units < 2.0 { '.' } else { '-' });
        } else if units >= word_gap {
            flush(&mut symbol, &mut text);
            text.push(' ');
        } else if units >= 2.0 {
            flush(&mut symbol, &mut text);
        }
    }
    flush(&mut symbol, &mut text);
    text.trim_end().to_string()
}

/// Where character gaps end and word gaps begin, in dits.
///
/// Standard spacing puts the two at 3 and 7 dits and a cut at 5 would do.
/// Farnsworth spacing stretches both (to 11 and 25 dits for 20 wpm characters
/// at 10 wpm overall), so the cut comes from the gaps themselves. Most gaps
/// of two dits or more are character gaps (words have several letters), so
/// their median is a character gap; word gaps are 7/3 as long in either
/// spacing, and the cut sits halfway between on a log scale, at
/// sqrt(7/3) = 1.53 times the median. Long silences, such as the pause
/// after one station stops and another is still sending, are outliers that
/// a median ignores. With fewer than three gaps there is too little to go
/// on, and the standard cut is used.
fn word_gap_units(runs: &[Run], dits: &[f64]) -> f64 {
    let mut gaps: Vec<f64> = runs
        .iter()
        .zip(dits)
        .filter(|(r, _)| !r.on)
        .map(|(r, d)| r.seconds / d)
        .filter(|&u| u >= 2.0)
        .collect();
    if gaps.len() < 3 {
        return 5.0;
    }
    gaps.sort_by(f64::total_cmp);
    (7.0f64 / 3.0).sqrt() * gaps[gaps.len() / 2]
}

/// Runs the speed tracker over `runs` in the order given and returns, for
/// each run, the dit length in force when it arrived.
///
/// The estimate comes from splitting the most recent marks into a short and a
/// long group. While the recent marks are all one length there is nothing to
/// split, so each element nudges the estimate instead.
fn track<'a>(runs: impl Iterator<Item = &'a Run>, mut dit: f64) -> Vec<f64> {
    let mut recent: std::collections::VecDeque<f64> = std::collections::VecDeque::with_capacity(RECENT_MARKS);
    let mut out = Vec::new();
    for r in runs {
        out.push(dit);
        if !r.on {
            continue;
        }
        let ideal = if r.seconds / dit < 2.0 { 1.0 } else { 3.0 };
        if recent.len() == RECENT_MARKS {
            recent.pop_front();
        }
        recent.push_back(r.seconds);
        let (lo, hi) = recent
            .iter()
            .fold((f64::INFINITY, 0.0f64), |(lo, hi), &m| (lo.min(m), hi.max(m)));
        if hi >= 2.0 * lo {
            dit = initial_dit(recent.make_contiguous()).unwrap_or(dit);
        } else {
            dit += 0.2 * (r.seconds / ideal - dit);
        }
    }
    out
}

/// The dit length a whole recording was sent at, from its runs: the
/// estimate [`decode_runs`] starts from. `None` if there are no marks.
pub fn estimate_dit(runs: &[Run]) -> Option<f64> {
    clean_runs(runs).map(|(dit, _)| dit)
}

/// The dit length of the fastest stretch of a recording: the 10th
/// percentile of the forward speed tracker's estimate over the marks. For a
/// steady sender it is the same as [`estimate_dit`].
fn fastest_dit(runs: &[Run]) -> Option<f64> {
    let (dit, runs) = clean_runs(runs)?;
    let tracked = track(runs.iter(), dit);
    let mut at_marks: Vec<f64> = runs
        .iter()
        .zip(&tracked)
        .filter(|(r, _)| r.on)
        .map(|(_, d)| *d)
        .collect();
    if at_marks.is_empty() {
        return None;
    }
    at_marks.sort_by(f64::total_cmp);
    Some(at_marks[at_marks.len() / 10])
}

/// Removes glitches and estimates the dit together.
///
/// The first estimate counts noise spikes as marks, which drags the dit
/// down and with it the glitch threshold (a third of a dit), so more spikes
/// survive. So: merge, re-estimate from what is left, and repeat until the
/// estimate moves by less than 1%.
fn clean_runs(runs: &[Run]) -> Option<(f64, Vec<Run>)> {
    let marks: Vec<f64> = runs.iter().filter(|r| r.on).map(|r| r.seconds).collect();
    let mut dit = initial_dit(&marks)?;
    let mut runs = merge_glitches(runs, dit / 3.0);
    for _ in 0..5 {
        let marks: Vec<f64> = runs.iter().filter(|r| r.on).map(|r| r.seconds).collect();
        let next = initial_dit(&marks).unwrap_or(dit);
        let settled = (next - dit).abs() < 0.01 * dit;
        dit = next;
        runs = merge_glitches(&runs, dit / 3.0);
        if settled {
            break;
        }
    }
    Some((dit, runs))
}

/// Picks, for each run, the forward or the backward estimate.
///
/// Where the two agree it makes no difference. Where they disagree, one
/// pass is lagging behind a speed change, the start of the message (the
/// forward pass has no history yet) or its end (likewise backwards). Within
/// each stretch of disagreement there is one point where the sender's speed
/// changed: before it the forward pass is right, after it the backward pass.
/// The point chosen is the one that leaves the marks closest to whole dits
/// and dahs.
fn combine(runs: &[Run], forward: &[f64], backward: &[f64]) -> Vec<f64> {
    let disagree = |i: usize| forward[i].max(backward[i]) > 1.25 * forward[i].min(backward[i]);
    let mut chosen = forward.to_vec();
    let mut i = 0;
    while i < runs.len() {
        if !disagree(i) {
            i += 1;
            continue;
        }
        let a = i;
        while i < runs.len() && disagree(i) {
            i += 1;
        }
        let b = i;
        let cost = |split: usize| -> f64 {
            (a..b)
                .filter(|&j| runs[j].on)
                .map(|j| misfit(runs[j].seconds, if j < split { forward[j] } else { backward[j] }))
                .sum()
        };
        let split = (a..=b).min_by(|&x, &y| cost(x).total_cmp(&cost(y))).unwrap_or(a);
        chosen[split..b].copy_from_slice(&backward[split..b]);
    }
    chosen
}

/// How badly `dit` explains a mark: its distance from the nearer of one and
/// three dits, as a fraction of that length, squared.
fn misfit(mark: f64, dit: f64) -> f64 {
    let units = mark / dit;
    let ideal = if units < 2.0 { 1.0 } else { 3.0 };
    ((units - ideal) / ideal).powi(2)
}

/// How many of the latest marks the dit estimate is taken from: about three
/// characters' worth.
const RECENT_MARKS: usize = 10;

/// Dit length from mark durations: two-means clustering of the marks, then
/// the average of the short cluster's mean and a third of the long
/// cluster's mean. Senders who stretch their dahs to 3.5 dits or more (many
/// do) pull the estimate up a little; the running update corrects it within
/// a few elements.
fn initial_dit(marks: &[f64]) -> Option<f64> {
    let lo = marks.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = marks.iter().copied().fold(0.0, f64::max);
    if marks.is_empty() || lo <= 0.0 {
        return None;
    }
    if hi < 2.0 * lo {
        return Some(marks.iter().sum::<f64>() / marks.len() as f64);
    }
    let (mut a, mut b) = (lo, hi);
    for _ in 0..10 {
        let split = 0.5 * (a + b);
        let (short, long): (Vec<f64>, Vec<f64>) = marks.iter().partition(|&&m| m < split);
        a = short.iter().sum::<f64>() / short.len().max(1) as f64;
        b = long.iter().sum::<f64>() / long.len().max(1) as f64;
    }
    Some(0.5 * (a + b / 3.0))
}

/// Merges runs shorter than `min_s` into their neighbours: a noise spike in
/// a gap and a dropout inside a mark both disappear. [`decode_runs`] calls
/// this with a third of its dit estimate.
pub fn merge_glitches(runs: &[Run], min_s: f64) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::with_capacity(runs.len());
    for r in runs {
        let mut r = *r;
        if r.seconds < min_s {
            if let Some(prev) = out.last() {
                r.on = prev.on;
            }
        }
        match out.last_mut() {
            Some(prev) if prev.on == r.on => prev.seconds += r.seconds,
            _ => out.push(r),
        }
    }
    out
}

/// Detector bandwidth used by [`decode`]. The low-pass works on the
/// mixed-down signal, so it keeps 40 Hz on each side of the tone: 80 Hz of
/// receiver bandwidth, about 3% of a 2500 Hz passband. That still copies 60
/// wpm keying, and it rejects a signal 150 Hz away that is 20 dB stronger.
/// It was 100 Hz with a Blackman filter until measurements showed how much
/// copy the extra noise cost (DESIGN.md).
pub const DEFAULT_BANDWIDTH_HZ: f64 = 40.0;

/// Finds the frequency of the strongest steady tone between `low_hz` and
/// `high_hz`, for when the operator has not said where the signal is.
///
/// Averages short-time spectra over the whole recording, so a keyed carrier
/// that is on about half the time stands well above white noise even when
/// it cannot be seen in any one frame, and refines the peak bin with a
/// parabola through its neighbours (in dB). Returns `None` for a recording
/// shorter than one frame.
pub fn find_tone(samples: &[f32], sample_rate: f64, low_hz: f64, high_hz: f64) -> Option<f64> {
    strongest_tone(samples, sample_rate, low_hz, high_hz).map(|(hz, _, _)| hz)
}

/// [`find_tone`]'s peak, how far it stands above the median level of the
/// band searched (as a power ratio) and how many spectra were averaged.
fn strongest_tone(samples: &[f32], sample_rate: f64, low_hz: f64, high_hz: f64) -> Option<(f64, f64, usize)> {
    use crate::dsp::spectrogram::Spectrogram;
    use crate::dsp::window::Window;
    // About 4 Hz bins at 8 kHz, refined below by interpolation: narrow
    // enough to split two signals a few tens of hertz apart, and the
    // quarter-second frames still fit a short recording.
    let size = (sample_rate / 2.0).max(16.0) as usize;
    let size = size.next_power_of_two() / 2;
    let spec = Spectrogram::new(size, size / 2, Window::BlackmanHarris);
    let frames = spec.frames(samples);
    if frames.is_empty() {
        return None;
    }
    let bin_hz = spec.bin_hz(sample_rate);
    let lo = ((low_hz / bin_hz).ceil() as usize).max(1);
    let hi = ((high_hz / bin_hz).floor() as usize).min(spec.bins() - 2);
    if lo >= hi {
        return None;
    }
    // Average power, not dB: a carrier keyed on half the time should count
    // as half its power, not as the mean of its on and off levels in dB.
    let mean: Vec<f64> = (0..spec.bins())
        .map(|b| frames.iter().map(|f| 10f64.powf(f[b] as f64 / 10.0)).sum::<f64>() / frames.len() as f64)
        .collect();
    let peak = (lo..=hi).max_by(|&a, &b| mean[a].total_cmp(&mean[b]))?;
    let db = |b: usize| 10.0 * mean[b].max(1e-30).log10();
    let (l, c, r) = (db(peak - 1), db(peak), db(peak + 1));
    let denom = l - 2.0 * c + r;
    let offset = if denom.abs() > 1e-12 {
        (0.5 * (l - r) / denom).clamp(-0.5, 0.5)
    } else {
        0.0
    };
    let mut band: Vec<f64> = mean[lo..=hi].to_vec();
    band.sort_by(f64::total_cmp);
    let median = band[band.len() / 2].max(1e-30);
    Some(((peak as f64 + offset) * bin_hz, mean[peak] / median, frames.len()))
}

/// The tone at points through the recording, as (seconds, hertz), for a
/// transmitter that drifts.
///
/// Looks at two-second windows a second apart, each searched within
/// `span_hz` of its neighbour's tone, so the track follows a slow slide
/// without jumping to another signal. The walk starts from the middle window,
/// searched within four times `span_hz` of `tone_hz`, and goes out to both
/// ends. A
/// window whose peak is not at least four times the median level of the
/// band (keying paused, or too much noise) keeps the previous tone. A
/// three-point median then removes single wrong windows.
pub fn track_tone(samples: &[f32], sample_rate: f64, tone_hz: f64, span_hz: f64) -> Vec<(f64, f64)> {
    let window = (2.0 * sample_rate) as usize;
    let hop = sample_rate as usize;
    let starts: Vec<usize> = {
        let mut v = vec![0];
        while v[v.len() - 1] + window < samples.len() {
            v.push(v[v.len() - 1] + hop);
        }
        v
    };
    let span = |start: usize| (start, (start + window).min(samples.len()));
    let step = |tone: &mut f64, start: usize, reach: f64| {
        let (a, b) = span(start);
        if let Some((hz, ratio, _)) = strongest_tone(&samples[a..b], sample_rate, *tone - reach, *tone + reach) {
            if ratio >= 4.0 {
                *tone = hz;
            }
        }
        *tone
    };
    // `tone_hz` usually comes from the whole recording, which for a steady
    // slide lies somewhere along it, nearest the middle. So start from the
    // middle window, searched four times as wide since nothing nearer is
    // known yet, and walk out both ways. Starting at the beginning put the
    // first window half the slide away from where the search was centred.
    let middle = starts.len() / 2;
    let mut hz = vec![tone_hz; starts.len()];
    let mut tone = tone_hz;
    hz[middle] = step(&mut tone, starts[middle], 4.0 * span_hz);
    for i in middle + 1..starts.len() {
        hz[i] = step(&mut tone, starts[i], span_hz);
    }
    let mut tone = hz[middle];
    for i in (0..middle).rev() {
        hz[i] = step(&mut tone, starts[i], span_hz);
    }
    let raw: Vec<(f64, f64)> = starts
        .iter()
        .zip(&hz)
        .map(|(&start, &f)| {
            let (a, b) = span(start);
            ((a + b) as f64 / 2.0 / sample_rate, f)
        })
        .collect();
    (0..raw.len())
        .map(|i| {
            let mut three = [raw[i.saturating_sub(1)].1, raw[i].1, raw[(i + 1).min(raw.len() - 1)].1];
            three.sort_by(f64::total_cmp);
            (raw[i].0, three[1])
        })
        .collect()
}

/// Detector bandwidth for the second pass of [`decode`], in hertz per
/// inverse dit: the half-amplitude point is at 0.65 / dit, 10.8 Hz at
/// 20 wpm. A filter matched to one dit (an average over exactly a dit's
/// length) falls to half amplitude at 0.60 / dit, so this is close to the
/// best a linear filter can do for one element at a time. Against 1.0, 0.8
/// and 0.5 over 10 to 50 wpm (`examples/morse_bandwidth.rs`), 0.65 had the
/// lowest error rate in six of eight cases and was 0.2 points off the best
/// in a seventh; in the eighth (10 wpm at -14 dB) every width fails.
pub const MATCHED_BANDWIDTH_DITS: f64 = 0.65;

/// Finds the keying with a filter matched to the sending speed.
///
/// Two passes: the first detects with the fixed [`DEFAULT_BANDWIDTH_HZ`] to
/// learn the sending speed, the second detects again with its bandwidth at
/// [`MATCHED_BANDWIDTH_DITS`] / dit. The narrower filter of a slow sender
/// lets in much less noise. When the speed changes within the recording,
/// the filter is matched to the fastest part, so no part of it is blurred.
/// Both passes follow the tone with [`track_tone`], so a drifting
/// transmitter stays inside the narrow filter. With no marks found,
/// returns the first pass's runs.
pub fn detect_matched(samples: &[f32], sample_rate: f64, tone_hz: f64) -> Vec<Run> {
    let track = track_tone(samples, sample_rate, tone_hz, DRIFT_SPAN_HZ);
    let first = detect_keying_along(samples, sample_rate, &track, DEFAULT_BANDWIDTH_HZ);
    match fastest_dit(&first) {
        Some(dit) => {
            let bandwidth = (MATCHED_BANDWIDTH_DITS / dit).clamp(5.0, 120.0);
            detect_keying_along(samples, sample_rate, &track, bandwidth)
        }
        None => first,
    }
}

/// How far from `tone_hz`, per second of recording, [`detect_matched`] lets
/// the tone wander: each two-second window of [`track_tone`] is searched
/// this far either side of the last.
pub const DRIFT_SPAN_HZ: f64 = 30.0;

/// Whether a steady tone stands out of the noise within 250 Hz of `tone_hz`:
/// the squelch that keeps [`decode`] from spelling out noise.
///
/// Averaged over enough spectra, the noise in each bin settles close to its
/// mean, so how far the strongest bin may stand above the band's median by
/// chance shrinks with the number of spectra `n` averaged. The limit is
/// 1 + 9/sqrt(n) as a power ratio: 1.6 for 30 seconds of noise, 3.3 for two,
/// above the worst of a thousand noise-only seeds at each length. A keyed
/// signal the decoder can copy stands far higher: 50 characters at -12 dB
/// reach about 14.
pub fn signal_present(samples: &[f32], sample_rate: f64, tone_hz: f64) -> bool {
    let low = (tone_hz - 250.0).max(50.0);
    let high = (tone_hz + 250.0).min(sample_rate / 2.0 - 50.0);
    match strongest_tone(samples, sample_rate, low, high) {
        Some((_, ratio, n)) => ratio > 1.0 + 9.0 / (n as f64).sqrt(),
        None => false,
    }
}

/// Decodes Morse audio keyed on `tone_hz`: [`detect_matched`], then
/// [`decode_runs`]. Returns an empty string when [`signal_present`] finds
/// no tone to decode.
pub fn decode(samples: &[f32], sample_rate: f64, tone_hz: f64) -> String {
    if !signal_present(samples, sample_rate, tone_hz) {
        return String::new();
    }
    decode_runs(&detect_matched(samples, sample_rate, tone_hz))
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
    fn farnsworth_spacing_sends_paris_at_the_overall_speed() {
        // Characters at 20 wpm, gaps stretched for 10 wpm overall: each
        // "PARIS " takes 60 / 10 = 6 s, of which 1.86 s is the characters.
        let fs = 8000.0;
        let k = Keying {
            farnsworth_wpm: Some(10.0),
            ..Keying::default()
        };
        assert!((31.0 * k.dit_s() + 4.0 * k.gap_s(3) + k.gap_s(7) - 6.0).abs() < 1e-9);
        assert_eq!(k.gap_s(1), k.dit_s());
        // Two words, no trailing word gap, plus room for the last fall.
        let audio = synthesize("PARIS PARIS", fs, &k);
        let expect = 2.0 * 6.0 - k.gap_s(7) + 0.005;
        assert!(
            (audio.len() as f64 / fs - expect).abs() < 0.001,
            "{} s",
            audio.len() as f64 / fs
        );
        // A Farnsworth speed at or above the character speed changes nothing.
        let same = Keying {
            farnsworth_wpm: Some(25.0),
            ..Keying::default()
        };
        assert_eq!(
            synthesize("PARIS", fs, &same),
            synthesize("PARIS", fs, &Keying::default())
        );
    }

    #[test]
    fn decodes_farnsworth_spacing() {
        let fs = 8000.0;
        for (chars, overall) in [(20.0, 10.0), (18.0, 5.0), (25.0, 15.0)] {
            let k = Keying {
                wpm: chars,
                farnsworth_wpm: Some(overall),
                ..Keying::default()
            };
            let text = "CQ CQ DE VE3XYZ K";
            assert_eq!(
                decode(&synthesize(text, fs, &k), fs, k.tone_hz),
                text,
                "{chars}/{overall} wpm"
            );
            // One word: every gap is a character gap, however long.
            assert_eq!(
                decode(&synthesize("VE3XYZ", fs, &k), fs, k.tone_hz),
                "VE3XYZ",
                "{chars}/{overall} wpm"
            );
        }
    }

    #[test]
    fn prosigns_are_keyed_as_one_symbol_and_decoded_by_name() {
        for (name, code) in PROSIGNS {
            assert!(char_for(code).is_none(), "{name} collides with a character");
            assert_eq!(text_for(code), format!("<{name}>"));
        }
        // <SK> is S and K with no character gap between them.
        let sk = key("<SK>");
        assert_eq!(sk.iter().filter(|s| !s.on).map(|s| s.units).max(), Some(1));
        assert_eq!(sk.iter().filter(|s| s.on).count(), 6);
        let fs = 8000.0;
        let k = Keying::default();
        let text = "TNX FER QSO 73 <SK>";
        assert_eq!(decode(&synthesize(text, fs, &k), fs, k.tone_hz), text);
        assert_eq!(decode(&synthesize("<SOS> <SOS>", fs, &k), fs, k.tone_hz), "<SOS> <SOS>");
    }

    #[test]
    fn stray_angle_brackets_are_dropped() {
        assert_eq!(key("A<B"), key("AB"));
        assert_eq!(key("A <> B"), key("A B"));
        assert_eq!(key("<AR>"), key("+"));
    }

    #[test]
    fn finds_the_tone_of_a_keyed_signal_in_noise() {
        use crate::channel::on_air;
        let fs = 8000.0;
        for (tone, seed) in [(550.0, 1), (812.5, 2), (1234.0, 3)] {
            let k = Keying {
                tone_hz: tone,
                ..Keying::default()
            };
            let text = "CQ CQ DE VE3XYZ K";
            let audio = on_air(&synthesize(text, fs, &k), 0.5, fs, -6.0, seed);
            let found = find_tone(&audio, fs, 200.0, 2500.0).unwrap();
            assert!((found - tone).abs() < 2.0, "{tone} Hz found at {found:.1} Hz");
            // Decoding on the found tone gives what the true tone gives.
            assert_eq!(decode(&audio, fs, found), decode(&audio, fs, tone), "{tone} Hz");
        }
        assert_eq!(find_tone(&[0.0; 100], fs, 200.0, 2500.0), None);
    }

    #[test]
    fn a_long_silence_does_not_turn_word_gaps_into_character_gaps() {
        // Two overs with three seconds of nothing between them, as when the
        // other station is too weak to hear.
        let fs = 8000.0;
        let k = Keying::default();
        let mut audio = synthesize("TEST K1ABC", fs, &k);
        audio.extend(std::iter::repeat_n(0.0, 3 * fs as usize));
        audio.extend(synthesize("TEST", fs, &k));
        assert_eq!(decode(&audio, fs, k.tone_hz), "TEST K1ABC TEST");
    }

    #[test]
    fn estimates_the_sending_speed_from_audio() {
        use crate::channel::on_air;
        let fs = 8000.0;
        for wpm in [8.0, 15.0, 25.0, 40.0] {
            let k = Keying {
                wpm,
                ..Keying::default()
            };
            let audio = on_air(&synthesize("CQ CQ DE VE3XYZ VE3XYZ K", fs, &k), 0.5, fs, 3.0, 11);
            let dit = estimate_dit(&detect_keying(&audio, fs, k.tone_hz, DEFAULT_BANDWIDTH_HZ)).unwrap();
            assert!(
                (dit / k.dit_s() - 1.0).abs() < 0.1,
                "{wpm} wpm: {:.1} ms for {:.1}",
                dit * 1e3,
                k.dit_s() * 1e3
            );
        }
        assert_eq!(
            estimate_dit(&[Run {
                on: false,
                seconds: 1.0
            }]),
            None
        );
    }

    #[test]
    fn drift_slides_the_tone_at_the_set_rate() {
        use crate::dsp::goertzel::Goertzel;
        let fs = 8000.0;
        let k = Keying {
            drift_hz_per_s: 2.0,
            ..Keying::default()
        };
        // A long run of dahs keeps the tone on most of the time.
        let audio = synthesize(&"O".repeat(40), fs, &k);
        let seconds = audio.len() as f64 / fs;
        let strongest = |from: usize, to: usize| -> f64 {
            (0..400)
                .map(|i| 650.0 + 0.5 * i as f64)
                .max_by(|&a, &b| {
                    let p = |f: f64| {
                        let mut g = Goertzel::new(fs, f);
                        audio[from..to].iter().for_each(|&x| g.push(x as f64));
                        g.power()
                    };
                    p(a).total_cmp(&p(b))
                })
                .unwrap()
        };
        let second = fs as usize;
        let late = audio.len() - second;
        assert!((strongest(0, second) - 701.0).abs() < 1.5);
        let expect = 700.0 + 2.0 * (seconds - 0.5);
        assert!((strongest(late, audio.len()) - expect).abs() < 1.5);
    }

    #[test]
    fn tone_track_follows_a_drifting_transmitter() {
        use crate::channel::on_air;
        let fs = 8000.0;
        let k = Keying {
            drift_hz_per_s: 2.0,
            ..Keying::default()
        };
        let audio = on_air(
            &synthesize("VE3XYZ DE K1ABC UR RST 579 579 NAME ALEN QTH TORONTO", fs, &k),
            0.5,
            fs,
            -6.0,
            12,
        );
        let track = track_tone(&audio, fs, 700.0, 30.0);
        assert!(track.len() > 20);
        // Inside the message the track is within 3 Hz of the true tone.
        let message_s = audio.len() as f64 / fs - 1.0;
        for &(t, hz) in track.iter().filter(|(t, _)| (1.5..message_s - 1.0).contains(t)) {
            let truth = 700.0 + 2.0 * (t - 0.5);
            assert!((hz - truth).abs() < 3.0, "at {t:.1} s: {hz:.1} Hz, sent {truth:.1}");
        }
    }

    #[test]
    fn decodes_a_transmitter_that_drifts_out_of_a_fixed_filter() {
        use crate::channel::on_air;
        let fs = 8000.0;
        let k = Keying {
            drift_hz_per_s: 2.0,
            ..Keying::default()
        };
        let text = "VE3XYZ DE K1ABC UR RST 579 579 NAME ALEN QTH TORONTO";
        // Over the message the tone moves 60 Hz, far outside the 11 Hz
        // matched filter at the starting tone.
        let audio = on_air(&synthesize(text, fs, &k), 0.5, fs, -3.0, 13);
        assert_eq!(decode(&audio, fs, 700.0), text);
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

    #[test]
    fn clean_keying_is_recovered_to_the_millisecond() {
        let fs = 8000.0;
        let k = Keying::default();
        let audio = synthesize("CQ", fs, &k);
        let runs = detect_keying(&audio, fs, k.tone_hz, 3.0 / k.dit_s());
        let want: Vec<(bool, f64)> = key("CQ").iter().map(|s| (s.on, s.units as f64 * k.dit_s())).collect();
        // Strip the silence before the first element (the filter's rise) and
        // after the last one (its fall); those are not part of the keying.
        let first = runs.iter().position(|r| r.on).unwrap();
        let last = runs.iter().rposition(|r| r.on).unwrap();
        let got: Vec<(bool, f64)> = runs[first..=last].iter().map(|r| (r.on, r.seconds)).collect();
        assert_eq!(got.len(), want.len(), "{got:?}");
        for ((on, t), (won, wt)) in got.iter().zip(&want) {
            assert_eq!(on, won);
            assert!((t - wt).abs() <= 0.002, "{t} vs {wt}");
        }
    }

    fn ideal_runs(text: &str, dit: f64) -> Vec<Run> {
        key(text)
            .iter()
            .map(|s| Run {
                on: s.on,
                seconds: s.units as f64 * dit,
            })
            .collect()
    }

    #[test]
    fn decodes_ideal_timing_at_any_speed() {
        for wpm in [5.0, 13.0, 25.0, 45.0] {
            let runs = ideal_runs("CQ CQ DE VE3XYZ K", 1.2 / wpm);
            assert_eq!(decode_runs(&runs), "CQ CQ DE VE3XYZ K", "{wpm} wpm");
        }
    }

    #[test]
    fn noise_spikes_inside_a_gap_are_ignored() {
        let mut runs = ideal_runs("TEST", 0.06);
        // A 10 ms crackle in the middle of the gap after the first T.
        runs[1] = Run {
            on: false,
            seconds: 0.085,
        };
        runs.insert(
            2,
            Run {
                on: true,
                seconds: 0.010,
            },
        );
        runs.insert(
            3,
            Run {
                on: false,
                seconds: 0.085,
            },
        );
        assert_eq!(decode_runs(&runs), "TEST");
    }

    #[test]
    fn unknown_patterns_show_as_an_asterisk() {
        // Nine dits run together: no character or prosign has that pattern.
        // (Eight is the "error" prosign, sent to retract a word.)
        let runs = ideal_runs("EEEEEEEEE", 0.06);
        let joined: Vec<Run> = runs
            .into_iter()
            .map(|r| {
                if r.on {
                    r
                } else {
                    Run {
                        on: false,
                        seconds: 0.06,
                    }
                }
            })
            .collect();
        assert_eq!(decode_runs(&joined), "*");
    }

    #[test]
    fn round_trip_through_noise() {
        use crate::channel::on_air;
        let fs = 8000.0;
        let text = "CQ CQ DE VE3XYZ VE3XYZ K";
        let k = Keying::default();
        // SNR in 2500 Hz; the detector keeps 80 Hz of it, so it sees about
        // 15 dB more.
        for (seed, snr) in [(1, 10.0), (2, 3.0), (3, 0.0)] {
            let audio = on_air(&synthesize(text, fs, &k), 0.5, fs, snr, seed);
            assert_eq!(decode(&audio, fs, k.tone_hz), text, "SNR {snr} dB");
        }
    }

    #[test]
    fn error_rate_stays_low_down_to_minus_five_db() {
        use crate::channel::on_air;
        use crate::measure::character_error_rate;
        let fs = 8000.0;
        let text = "VE3XYZ DE K1ABC UR RST 579 579 NAME ALEN QTH TORONTO";
        let k = Keying::default();
        let mut total = 0.0;
        for seed in 0..8 {
            let audio = on_air(&synthesize(text, fs, &k), 0.5, fs, -5.0, 100 + seed);
            total += character_error_rate(text, &decode(&audio, fs, k.tone_hz));
        }
        let cer = total / 8.0;
        assert!(cer < 0.03, "CER at -5 dB: {cer:.3}");
    }

    #[test]
    fn noise_spikes_do_not_shrink_the_glitch_threshold() {
        // At -7 dB the detector passes many short noise marks. Taken at face
        // value they halve the first dit estimate, the glitch filter's cut
        // falls with it, and the spikes it should remove survive. With the
        // estimate refined after merging, copy stays usable here.
        use crate::channel::on_air;
        use crate::measure::character_error_rate;
        let fs = 8000.0;
        let text = "VE3XYZ DE K1ABC UR RST 579 579 NAME ALEN QTH TORONTO";
        let k = Keying::default();
        let mut total = 0.0;
        for seed in 0..8 {
            let audio = on_air(&synthesize(text, fs, &k), 0.5, fs, -7.0, 200 + seed);
            total += character_error_rate(text, &decode(&audio, fs, k.tone_hz)).min(1.0);
        }
        let cer = total / 8.0;
        assert!(cer < 0.15, "CER at -7 dB: {cer:.3}");
    }

    #[test]
    fn follows_the_sender_through_a_change_of_speed_in_either_direction() {
        // The call at one speed, the rest at double or half that, as when a
        // sender relaxes once the exchange starts or slows down for a weak
        // station. Every element on both sides of the change must be read.
        let fs = 8000.0;
        let slow = Keying {
            wpm: 15.0,
            ..Keying::default()
        };
        let fast = Keying {
            wpm: 30.0,
            ..Keying::default()
        };
        for (first, second) in [(&slow, &fast), (&fast, &slow)] {
            let mut audio = synthesize("VE3XYZ DE K1ABC", fs, first);
            audio.extend(std::iter::repeat_n(0.0, (7.0 * second.dit_s() * fs) as usize));
            audio.extend(synthesize("GM OM TNX FER CALL", fs, second));
            let got = decode(&audio, fs, 700.0);
            assert_eq!(
                got, "VE3XYZ DE K1ABC GM OM TNX FER CALL",
                "{} to {} wpm",
                first.wpm, second.wpm
            );
        }
    }

    #[test]
    fn a_fade_does_not_leave_the_threshold_above_the_signal() {
        use crate::channel::{add_noise_for_power, fade, power};
        // A strong signal fading at 0.5 Hz. With the threshold tied to a
        // level that only moved while the key was down, this seed lost
        // 11 seconds of keying after a peak.
        let fs = 8000.0;
        let k = Keying::default();
        let text = "VE3XYZ DE K1ABC UR RST 579 579 NAME ALEN QTH TORONTO";
        let clean = synthesize(text, fs, &k);
        let mut signal = clean.clone();
        fade(&mut signal, fs, 0.5, 101);
        let mut audio = vec![0.0f32; 4000];
        audio.extend(signal);
        audio.extend(vec![0.0f32; 4000]);
        add_noise_for_power(&mut audio, power(&clean), fs, 30.0, 5001);
        let runs = detect_matched(&audio, fs, k.tone_hz);
        let first = runs.iter().position(|r| r.on).unwrap();
        let last = runs.iter().rposition(|r| r.on).unwrap();
        let longest = runs[first..last]
            .iter()
            .filter(|r| !r.on)
            .map(|r| r.seconds)
            .fold(0.0, f64::max);
        // The longest gap the sender keys is a word gap, 0.42 s. The deepest
        // fade in this recording still hides 1.6 s; the old threshold lost
        // 11.6 s.
        assert!(longest < 3.0, "a {longest:.1} s stretch went missing");
    }

    #[test]
    fn noise_alone_decodes_to_nothing() {
        use crate::dsp::noise::WhiteNoise;
        let fs = 8000.0;
        for seed in 0..20 {
            let mut noise = WhiteNoise::new(seed, 0.1);
            let audio: Vec<f32> = (0..(10.0 * fs) as usize).map(|_| noise.next_sample() as f32).collect();
            assert_eq!(decode(&audio, fs, 700.0), "", "seed {seed}");
        }
    }

    #[test]
    fn the_squelch_opens_for_a_signal_at_the_edge_of_copy() {
        let fs = 8000.0;
        let k = Keying::default();
        let clean = synthesize("CQ DE VE3XYZ K", fs, &k);
        for seed in 0..20 {
            let audio = crate::channel::on_air(&clean, 0.5, fs, -13.0, seed);
            assert!(signal_present(&audio, fs, k.tone_hz), "seed {seed}");
        }
    }
}
