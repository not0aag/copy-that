# copy-that

Decodes the old data-over-sound radio modes from audio. Today that means
Morse code; RTTY, PSK31, APRS packets, Hellschreiber, NAVTEX, weather fax and
SSTV pictures follow, one at a time, each with its own encoder so the decoder
can be tested against signals whose content is known exactly.

"Copy that" is what radio operators say for "received and understood".

```console
$ copythat encode cw "CQ DE VE3XYZ K" cq.wav --wpm 22
$ copythat decode cw cq.wav
CQ DE VE3XYZ K
```

## How well the Morse decoder copies

Measured by encoding a 50-character exchange at 20 wpm, adding white noise,
decoding, and counting the edits needed to get the original back, averaged
over 20 noise seeds. SNR is quoted in a 2500 Hz bandwidth, the convention
WSJT-X and fldigi use, so these figures line up with what their meters show.

| SNR in 2500 Hz | character error rate |
| --- | --- |
| 0 dB | 0.0% |
| -3 dB | 0.0% |
| -5 dB | 1.6% |
| -6 dB | 35% |
| -7 dB | garbage |

The drop between -5 and -6 dB is the detector's threshold starting to split
noise into extra dits. A trained ear still copies at -10 dB or lower, so there
is a lot of room left here.

The decoder follows changes in sending speed. It keeps the last ten marks,
splits them into dits and dahs, and takes the dit length from that. When the
speed doubles mid-message the first word after the change is lost while the
window refills.

## What is inside

Nothing outside the standard library. The signal-processing parts every mode
will share are in `src/dsp/`:

- a numerically controlled oscillator that keeps its phase across retunes
  (phase kept in turns as `f64`, accurate to microradians after an hour)
- Blackman-windowed FIR low-pass filters and a streaming FIR
- a Goertzel single-frequency detector
- an RBJ band-pass biquad
- an envelope follower and AGC
- seeded xoshiro256** noise, so every error-rate figure can be reproduced

`src/channel.rs` adds noise at a stated SNR; `src/measure.rs` scores the
result.

## Building

Rust 1.85 or newer.

```console
$ cargo build --release
$ cargo test
```

## Licence

MIT or Apache-2.0, at your option.
