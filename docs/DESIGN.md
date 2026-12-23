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

**Test signals.** Every noisy test signal sits inside half a second of noise
on each side, as a receiver hears it, with the noise level set against the
signal alone.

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

The dit length is not known in advance and drifts as a person sends. A
tracker keeps the ten most recent marks (about three characters) and splits
them into a short and a long cluster with two-means; the dit estimate is the
average of the short cluster's mean and a third of the long cluster's mean.
While the recent marks are all one length (a run of E, I, S, H or T, M, O)
there is nothing to split, so each element nudges the estimate by 20% toward
what its own length implies.

A tracker that only looks back is always behind a change: after a sender
doubles speed, the first ten fast marks are read against the old dit and the
whole first word is lost. So the tracker runs twice, forwards and backwards
through the message. Each pass lags on a different side of a change, and
both lag at the end they start from. Where the two estimates agree within
25% either will do. Where they disagree, there is one point in that stretch
where the sender's speed changed: before it the forward estimate is right,
after it the backward one. The decoder tries every split point and keeps
the one with the smallest misfit, the sum over the marks of

$$\left(\frac{m/d - k}{k}\right)^2, \qquad k = \begin{cases}1 & m/d < 2\\3 & \text{otherwise}\end{cases}$$

for mark length $m$ and dit estimate $d$: how far each mark sits from a whole
dit or dah.

With the dit known, runs are classified by length in dits: marks under 2 are
dits, longer ones dahs, and gaps of 2 or more end a character. The cuts sit
between the ideal lengths (1 and 3).

The cut between character and word gaps cannot be fixed, because Farnsworth
spacing stretches both: with 20 wpm characters at 10 wpm overall a
character gap is 11 dits and a word gap 25. Word gaps are 7/3 of character
gaps in either spacing, and most gaps of 2 dits or more are character gaps,
because words have several letters. So the decoder takes the median of
those gaps as a character gap and cuts at $\sqrt{7/3} \approx 1.53$ times it,
halfway between the two on a log scale: 4.6 dits for standard spacing. A
median ignores the long silences between overs. (A first version split the
gaps into two groups by two-means; one three-second pause became a group of
its own, and every word gap was read as a character gap.) With fewer than
three gaps the standard cut at 5 dits is used. Before
any of this, runs shorter than a third of a dit are merged into their
neighbours, which removes most single-frame noise spikes and dropouts. The
first dit estimate counts every detected mark, spikes included, so the
merge and the estimate are repeated until the estimate settles (next
section).

### Where it breaks, and what fixed the first break

Copy used to fall off a cliff between -5 and -7 dB: 25% of characters wrong
at -6 dB, 93% at -7. The obvious suspect was the detector, since at -6 dB
its 200 Hz sees only about 5 dB SNR. `examples/morse_errors.rs` checked that
by lining the detector's runs (after the glitch filter) up against the
keying that was sent, and found only 2.7 marks or gaps wrong per 100 sent
marks at -6 dB: far too few for 25% character errors.

The same example decodes the runs a second time with the dit length fixed at
its true value, and that copy was much better (6.7% at -6 dB). That pointed
at the dit estimate, and a trace of it showed where it went wrong: not in
the running updates but in the very first estimate. It was taken from every
detected mark, and at low SNR many of those are noise spikes of 10 to 20 ms.
They pulled the short cluster down, so the first estimate came out at 35 ms
for a 60 ms dit. The glitch filter's cut is a third of the dit, so it fell
to 12 ms and let through most of the spikes it exists to remove.

The fix merges glitches, re-estimates the dit from what is left, and repeats
until the estimate moves by less than 1%. Character error rate, 20 seeds:

| SNR | before | after |
| --- | --- | --- |
| -5 dB | 2.2% | 0.4% |
| -6 dB | 24.9% | 2.1% |
| -7 dB | 93.1% | 6.2% |
| -8 dB | 100% | 22% |

The tracked decoder now does better than decoding with the true dit (6.7%
at -6 dB, 19% at -7), because it adapts to the lengths the detector
actually produces, which noise and the filter's rise time stretch a little.

Tracking the speed in both directions (previous section) brought -6 dB to
1.9% and -7 dB to 5.9%.

Until then every measurement started the audio on the first key-down. A
receiver never hears that: it is listening before the transmission and
after it. The tests now put half a second of noise on each side, with the
noise level still set against the signal alone (`channel::on_air`). That
moved -6 dB to 1.3%, because the detector's filters no longer start
exactly on a mark, and -7 dB to 7.6%, because noise in the margins can now
come out as characters.

What is left: about half of the remaining edits fall in the first and last
words, which are a quarter of the text (7 of about 14 at -6 dB, 35 of about
79 at -7 dB, 20 seeds). That is where the threshold levels and the speed
trackers have the least history, and at -7 dB also where noise before the
message gets decoded. Next come a squelch that ignores stretches with no
keying in them, then the detector improvements (integrating over a dit
instead of a fixed filter, a locally tracked threshold, soft decisions),
measured the same way.

## PNG output

Pictures are written by the crate itself. Scanlines go unfiltered into a
zlib stream compressed with LZ77 (hash chains over a 32 KiB window, greedy
matching, up to 64 candidates per position) and deflate's fixed Huffman
codes. For the flat colours of charts and waterfalls this is nearly all of
the gain a full encoder would give: the error-rate chart is 13 KB, against
864 KB uncompressed. Data that does not shrink goes out as stored blocks.
CRC-32 and Adler-32 are computed with their standard check values tested.
