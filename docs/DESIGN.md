# Design notes

The README says what copy-that does and how well. This file has the maths
behind it: the conventions the numbers use, and why each block is built the
way it is. Formulas are written for GitHub's math rendering.

## Conventions

**Samples.** Audio is `f32` in [-1, 1). All filter and oscillator state is
`f64`, so hours of audio don't accumulate rounding error.

**SNR.** Every SNR in the crate is quoted in a 2500 Hz reference bandwidth,
the convention WSJT-X and fldigi use. White noise of variance $\sigma^2$ at
sample rate $f_s$ spreads evenly over $0 \ldots f_s/2$, so the part of it a
2500 Hz passband sees is $\sigma^2 \cdot 2500 / (f_s/2)$. For a signal of mean
power $P$ (gaps included, as a receiver's meter sees it), the noise added for
a target SNR is

$$\sigma = \sqrt{\frac{P}{10^{\mathrm{SNR}/10}} \cdot \frac{f_s/2}{2500}}$$

A narrow mode can therefore copy at a negative SNR: its own filter is far
narrower than 2500 Hz. The Morse detector keeps 200 Hz of the passband (see
below), so it sees $10\log_{10}(2500/200) \approx 11$ dB more SNR than the
quoted figure.

**Error rate.** Character error rate is the Levenshtein distance between sent
and decoded text divided by the length of the sent text. It can exceed 1 when
the decoder invents characters; the README caps each message at 1, because
past that point the output is noise and the exact figure means nothing.

**Randomness.** Noise comes from xoshiro256\*\* seeded through SplitMix64 and
shaped into Gaussians with the polar Box-Muller method. Every figure in the
README names its seeds.

## DSP core

### Oscillator

The numerically controlled oscillator keeps its phase in turns (cycles), not
radians, as an `f64` wrapped to [0, 1). Adding $f/f_s$ per sample and taking
the fractional part loses no precision as time goes on, which a radian
accumulator does once it reaches thousands. Retuning changes only the step,
so the phase stays continuous, as a real transmitter's would.

### FIR low-pass

Taps are an ideal low-pass impulse response (a sinc at cutoff $f_c$) cut to
$N$ samples and shaped by a Blackman window, then scaled to unit gain at DC:

$$h[n] = 2 f_c\,\mathrm{sinc}\bigl(2 f_c (n - M)\bigr) \cdot w_{\mathrm{Blackman}}[n], \quad M = (N-1)/2$$

with $f_c$ in cycles per sample. Blackman gives a stopband near -74 dB, below
the noise floor of 16-bit recordings, for a transition band about
$5.5 f_s / N$ wide. $N$ is odd so the delay $M$ is a whole number of samples
and the decoders can line filtered audio up with the original exactly.

The streaming filter keeps its history twice over in one buffer, so every
output is a single contiguous dot product with no wrap-around branch.

### Goertzel

A one-bin DFT computed with a second-order recursion. The power is divided by
the square of the block length, so the result does not depend on how long
the block was: a unit-amplitude tone centred on the bin reads $1/4$ (the
$1/2$ amplitude each of the positive and negative frequency bins carries,
squared).

### Band-pass biquad

Robert Bristow-Johnson's cookbook band-pass with constant 0 dB peak gain,
run in transposed direct form II. The bilinear transform squeezes the band
edges slightly as the centre moves toward $f_s/2$: at 700 Hz in 8 kHz the
-3 dB points land near -3.2 dB. Nothing in the crate depends on the exact
edge.

### Spectra

The FFT is iterative radix-2 with the twiddles and bit-reversal table
computed once per size. Spectra use periodic windows (a window of length $N$
is the first $N$ points of a symmetric one of length $N+1$), which is what
overlapped frames want.

Each bin is scaled so a bin-centred sine of amplitude $A$ reads
$20\log_{10} A$ dB:

$$A_k = \frac{2\,|X_k|}{N \cdot \mathrm{CG}}, \qquad \mathrm{CG} = \frac{1}{N}\sum_n w[n]$$

where CG, the window's coherent gain, is 0.5 for Hann and 0.35875 for
Blackman-Harris. Waterfalls use Blackman-Harris: its sidelobes sit near
-92 dB, so a weak signal a few bins from a strong one stays visible. A test
puts a -80 dB tone 60 Hz from a full-scale one and checks that
Blackman-Harris shows it and Hann does not.

## Morse

### Timing

ITU-R M.1677-1: a dit is one unit, a dah three, the gap inside a character
one, between characters three, between words seven. "PARIS " is exactly 50
units, so at $W$ words per minute

$$t_{\mathrm{dit}} = \frac{60}{50 W} = \frac{1.2}{W}\ \mathrm{s}$$

which is 60 ms at 20 wpm.

### Synthesis

Each element is switched on and off with a 5 ms raised-cosine edge instead of
a hard step. A hard step spreads energy hundreds of hertz either side of the
tone (key clicks); the raised cosine keeps it inside the keying bandwidth.
The buffer also ends with room for the last fall: a buffer that stops at full
amplitude is itself a hard step, and a test caught exactly that as a
spectral floor under the whole signal.

### Detection

1. Mix the audio down by the tone frequency, so the tone sits at 0 Hz as a
   complex baseband signal $I + jQ$.
2. Low-pass $I$ and $Q$ at 100 Hz with the FIR above. Because the signal is
   now at 0 Hz, this keeps 100 Hz on each side of the tone: 200 Hz of
   receiver bandwidth. It throws away 92% of the noise in a 2500 Hz passband
   and still passes 40 wpm keying.
3. Average the magnitude $\sqrt{I^2 + Q^2}$ over 1 ms frames.
4. Threshold the frames. The tone level and noise level are tracked
   separately, starting from the 90th and 10th percentiles of the whole
   track (not the extremes, so one noise spike cannot set the tone level).
   The threshold sits halfway between them with 10% hysteresis, and each
   frame nudges whichever level it was classed as by 1%.

The result is a list of on and off runs with their lengths.

### Decoding

The dit length is not known in advance and drifts as a person sends. The
decoder keeps the ten most recent marks (about three characters) and splits
them into a short and a long cluster with two-means. The dit estimate is the
average of the short cluster's mean and a third of the long cluster's mean.
While the recent marks are all one length (a run of E, I, S, H or T, M, O)
there is nothing to split, so each element nudges the estimate by 20% toward
what its own length implies.

With the dit known, runs are classified by length in dits: marks under 2 are
dits, longer ones dahs; gaps of 2 or more end a character, 5 or more a word.
The cut points sit between the ideal lengths (1 and 3; 1, 3 and 7). Marks
shorter than a third of a dit are merged into the gap around them, which
removes most single-frame noise spikes.

### Where it breaks

Copy is clean to -4 dB and falls apart between -5 and -7 dB. The obvious
suspect was the detector: at -6 dB its 200 Hz sees only about 5 dB SNR, so
noise should split dahs and add false dits. `examples/morse_errors.rs`
checked that by lining the detector's runs (after the glitch filter) up
against the keying that was sent:

| SNR | marks or gaps wrong, per 100 sent marks |
| --- | --- |
| -5 dB | 0.6 |
| -6 dB | 2.7 |
| -7 dB | 7.7 |

That is far too few to explain a 25% character error rate at -6 dB. Decoding
the same runs with the true dit length, instead of the tracked one, settles
it (20 seeds each; the same example prints this table too):

| SNR | decoder as it is | same runs, true dit |
| --- | --- | --- |
| -5 dB | 2.2% | 1.4% |
| -6 dB | 24.9% | 6.7% |
| -7 dB | 93.1% | 18.9% |
| -8 dB | 100% | 45.0% |

Most of the cliff is the speed tracker. One bad element, a dah read short or
a dit stretched by noise, lands in the ten-mark window, the two-means split
moves, the dit estimate jumps, and every element after it is classified
against the wrong length until the window refills. One detector error turns
into several character errors.

So the next work starts in the decoder: a dit estimate that one outlier
cannot move (a median, or two-means with outlier rejection), and a check
that a new estimate explains the recent marks better than the old one
before it is accepted. The detector improvements (integrating over a dit,
a locally tracked threshold, soft decisions) come after, measured the same
way.

## PNG output

Pictures are written by the crate itself. Scanlines go unfiltered into a
zlib stream compressed with LZ77 (hash chains over a 32 KiB window, greedy
matching, up to 64 candidates per position) and deflate's fixed Huffman
codes. For the flat colours of charts and waterfalls this is nearly all of
the gain a full encoder would give: the error-rate chart is 13 KB, against
864 KB uncompressed. Data that does not shrink goes out as stored blocks.
CRC-32 and Adler-32 are computed with their standard check values tested.
