# copy-that

Decodes the old data-over-sound radio modes from audio. Today that means
Morse code; RTTY, PSK31, APRS packets, Hellschreiber, NAVTEX, weather fax and
SSTV pictures follow, one at a time, each with its own encoder so the decoder
can be tested against signals whose content is known exactly.

"Copy that" is what radio operators say for "received and understood".

```console
$ copythat encode cw "CQ DE VE3XYZ K" cq.wav --wpm 22 --tone 650
$ copythat decode cw cq.wav
CQ DE VE3XYZ K
```

The decoder finds the signal on its own: without `--tone` it takes the
strongest steady tone between 200 and 2500 Hz in the spectrum of the whole
recording.

![Waterfall of a Morse call buried in noise at -6 dB, with the sent and decoded text under it](docs/images/cw-waterfall.png)

A Morse call at -6 dB SNR. Every pixel is drawn by this crate: the noise,
the FFT, the colour map, the font and the PNG encoder. The call sits inside
half a second of noise on each side, as a receiver hears it, and the
decoder copies every character.

## How well the Morse decoder copies

![Character error rate against SNR for Morse at 20 wpm](docs/images/cw-error-rate.png)

Measured by encoding a 50-character exchange at 20 wpm, placing it inside
half a second of silence on each side, adding white noise (its level set
against the signal, not the padding), decoding, and counting the edits needed to get the original back, averaged
over 20 noise seeds. SNR is quoted in a 2500 Hz bandwidth, the convention
WSJT-X and fldigi use, so these figures line up with what their meters show.

| SNR in 2500 Hz | characters wrong |
| --- | --- |
| -8 dB and above | 0.0% |
| -9 dB | 0.6% |
| -10 dB | 1.8% |
| -11 dB | 6.5% |
| -12 dB | 18% |
| -13 dB | 66% |
| -14 dB and below | nothing usable |

Three changes moved this curve down by about 8 dB in all. The first
estimate of the dit length used to count noise spikes as dits, came out
too short, and let more spikes through the glitch filter that depends on
it; it is now re-estimated after the filter until it settles. The
detector's low-pass went from a 100 Hz Blackman filter to a 40 Hz Kaiser
design. And the decoder now listens twice: once to learn the sending
speed, then again through a filter matched to that speed, about 11 Hz wide
at 20 wpm. [docs/DESIGN.md](docs/DESIGN.md) has the measurements.

The decoder follows changes in sending speed. It estimates the dit length
from the last ten marks, once reading forwards through the message and once
backwards, and reads each element with whichever estimate has already
settled there. A sender who doubles or halves their speed mid-message loses
no characters on either side of the change. Farnsworth spacing, where
characters go at full speed and the gaps between them are stretched (how
most people learn), decodes too: the cut between character and word gaps
comes from the gaps in the recording, not a fixed five dits.

```console
$ copythat encode cw "CQ DE VE3XYZ K" slow.wav --wpm 20 --farnsworth 8
$ copythat decode cw slow.wav
CQ DE VE3XYZ K
```

A transmitter that drifts as it warms up is followed too. The decoder
tracks the tone through the recording and its mixer slides along with it,
so the narrow filter stays on the signal: a 4 Hz/s drift, 120 Hz over a
30-second message, copies without an error at -6 dB, where the same
passes held at one tone lost the whole text.

So is a signal that fades in and out, the slow rise and fall of a path
over the ionosphere. The threshold follows the signal down into a fade
within a fraction of a second, so with fades about every two seconds at
10 dB, 6% of characters come out wrong, where a threshold set by the
strongest marks lost 46%.

![Waterfall of the same call fading in and out at 10 dB, dimming around 5, 11 and 15 seconds, decoded without an error](docs/images/cw-fading.png)

That is the first seed tried, not a picked one; across ten seeds of a
longer message at this SNR, about one character in sixteen is wrong.

A recording with no signal in it decodes to nothing rather than a page of
random letters: before decoding, a squelch checks that a tone stands out
of the noise near the frequency it was told or found, and `copythat
decode` says so on stderr when none does.

Prosigns, two letters sent as one symbol with no gap between them, are
written in angle brackets both ways:

```console
$ copythat encode cw "TNX 73 <SK>" end.wav
$ copythat decode cw end.wav
TNX 73 <SK>
```

## Drawing a waterfall

```console
$ copythat waterfall recording.wav waterfall.png --from 300 --to 1200
```

Any WAV works: 8, 16, 24 or 32-bit integer or 32 or 64-bit float, mono or
stereo. Time runs down the page, frequency across, and the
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
