# copy-that

Decodes the old data-over-sound radio modes from audio. Today that means
Morse code; RTTY, PSK31, APRS packets, Hellschreiber, NAVTEX, weather fax and
SSTV pictures follow, one at a time, each with its own encoder so the decoder
can be tested against signals whose content is known exactly.

"Copy that" is what radio operators say for "received and understood".

![Waterfall of a Morse call buried in noise at -5 dB, with the sent and decoded text under it](docs/images/cw-waterfall.png)

A Morse call at -5 dB SNR, the edge of what the decoder copies today. Every
pixel is drawn by this crate: the noise, the FFT, the colour map, the font and
the PNG encoder. The keying is plain to the eye, and the decoder still drops
two characters, which shows how much room is left.

```console
$ copythat encode cw "CQ DE VE3XYZ K" cq.wav --wpm 22
$ copythat decode cw cq.wav
CQ DE VE3XYZ K
```

## How well the Morse decoder copies

![Character error rate against SNR for Morse at 20 wpm](docs/images/cw-error-rate.png)

Measured by encoding a 50-character exchange at 20 wpm, adding white noise,
decoding, and counting the edits needed to get the original back, averaged
over 20 noise seeds. SNR is quoted in a 2500 Hz bandwidth, the convention
WSJT-X and fldigi use, so these figures line up with what their meters show.

| SNR in 2500 Hz | characters wrong |
| --- | --- |
| -3 dB and above | 0.0% |
| -4 dB | 0.4% |
| -5 dB | 2.2% |
| -6 dB | 24.9% |
| -7 dB | 93.1% |
| -8 dB and below | nothing usable |

Most of the fall between -5 and -7 dB is not noise fooling the detector but
the speed tracker: one misread element shifts the dit estimate and the
characters after it are read against the wrong length. Decoding the same
detector output with the true dit length gives 6.7% at -6 dB instead of 25%.
[docs/DESIGN.md](docs/DESIGN.md) has the measurement. A trained ear still
copies at -10 dB or lower, so there is plenty left to win.

The decoder follows changes in sending speed. It keeps the last ten marks,
splits them into dits and dahs, and takes the dit length from that. When the
speed doubles mid-message the first word after the change is lost while the
window refills.

## Drawing a waterfall

```console
$ copythat waterfall recording.wav waterfall.png --from 300 --to 1200
```

Any 16-bit WAV works. Time runs down the page, frequency across, and the
levels are picked from the recording so quiet and loud files both come out
readable.

## Regenerating the pictures and numbers

```console
$ cargo run --release --example readme_data
```

Everything is seeded, so the pictures and the table above come out the same
on any machine.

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
- a radix-2 FFT, Hann and Blackman-Harris windows, and short-time spectra
  calibrated so a full-scale sine reads 0 dB

`src/channel.rs` adds noise at a stated SNR; `src/measure.rs` scores the
result. `src/picture/` draws: colour maps, a canvas, a 5x7 font, line charts
and waterfalls. `src/io/` reads and writes WAV and writes PNG, with its own
deflate compressor and checksums.

## Building

Rust 1.85 or newer.

```console
$ cargo build --release
$ cargo test
```

## Licence

MIT or Apache-2.0, at your option.
