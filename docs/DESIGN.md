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
narrower than 2500 Hz. The Morse detector keeps 80 Hz of the passband (see
below), so it sees $10\log_{10}(2500/80) \approx 15$ dB more SNR than the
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

When the transition width matters more than a fixed stopband, as when a
strong signal sits just outside the band, the Kaiser design takes the spec
directly. For stopband attenuation $A$ dB over a transition $\Delta f$ wide,

$$\beta = 0.1102\,(A - 8.7) \ \ (A > 50), \qquad N \approx \frac{A - 8}{2.285 \cdot 2\pi\,\Delta f / f_s} + 1$$

and the window is $I_0\bigl(\beta\sqrt{1 - (n/M)^2}\bigr) / I_0(\beta)$, with
$I_0$ the zeroth-order modified Bessel function, summed as a power series.
A test checks each design against its own spec at every frequency.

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
2. Drop to about 1 kHz, one sample per 1 ms frame. An anti-alias low-pass
   (Kaiser, flat to twice the detector bandwidth, 60 dB down from 450 Hz,
   81 taps at 8 kHz) runs at the full rate, and only every eighth output
   is computed.
3. Low-pass $I$ and $Q$ again at the low rate with a Kaiser-window FIR
   whose half-amplitude point is at 40 Hz: flat to 20 Hz, 60 dB down from
   60 Hz. That takes 93 taps at 1 kHz, where it would take 727 at 8 kHz.
   Because the signal is now at 0 Hz, this keeps 40 Hz on each side of the
   tone: 80 Hz of receiver bandwidth, about 3% of a 2500 Hz passband. It
   still passes 60 wpm keying. (The commit that added the decimation gives
   485 and 61 taps; those figures were wrong, these are counted.)
4. Take the magnitude $\sqrt{I^2 + Q^2}$ of each 1 ms sample.
5. Threshold the frames. The tone level and noise level are tracked
   separately, starting from the means of the two groups of frames found
   by two-means seeded at the 10th and 90th percentiles (not the extremes,
   so one noise spike cannot set the tone level).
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

### The detector filter

With the decoder no longer falling over, the detector's 100 Hz Blackman
filter was the next suspect. It kept 200 Hz of receiver noise, and its
transition band was 137 Hz wide. Keying at 20 wpm needs far less than that:
the threshold only has to see each element's level, not its edges in
detail. A Kaiser low-pass with its half-amplitude point at 40 Hz keeps 80
Hz and still decodes 60 wpm at 0 dB. Character error rate, 20 seeds:

| SNR | 100 Hz Blackman | 40 Hz Kaiser |
| --- | --- | --- |
| -7 dB | 7.3% | 0.3% |
| -8 dB | 22.7% | 1.5% |
| -9 dB | 61% | 6.6% |
| -10 dB | 100% | 20% |

A 30 Hz design copies a little better in noise (-8 dB: 1.2%) but its
impulse response is longer than a dit, and it loses a neighbour 100 Hz
away that the 40 Hz design rejects. 50 Hz lets in visibly more noise
(-8 dB: 3.6%).

`examples/morse_selectivity.rs` puts a second station beside the wanted one
(wanted at 0 dB SNR, noise set against it alone) and counts exact copies
out of 10:

| neighbour | +0 dB | +10 dB | +20 dB | +30 dB |
| --- | --- | --- | --- | --- |
| 75 Hz away | 10 | 10 | 0 | 0 |
| 100 Hz away | 10 | 10 | 6 | 0 |
| 150 Hz away | 10 | 10 | 10 | 0 |
| 200 Hz away | 10 | 10 | 10 | 10 |
| 300 Hz away | 10 | 10 | 10 | 10 |

The failure at 150 Hz and +30 dB is not the filter: with 60 dB of
stopband the neighbour's carrier arrives 30 dB below the wanted signal.
It is the neighbour's own key clicks. With its edges softened from 5 ms to
12 ms the same cell copies 10 out of 10, and so does 100 Hz at +20 dB.

### Listening twice

A fixed bandwidth has to suit the fastest sender it expects, so for anyone
slower it lets in noise the keying does not need. The decoder now detects
twice. The first pass, at the fixed 40 Hz, only has to get the speed
right. The second pass detects again with the half-amplitude point at
$c / t_{\mathrm{dit}}$ and decodes that.

The natural choice of $c$ comes from the matched filter. The best linear
filter for finding a rectangular pulse of length $T$ in white noise
averages over exactly $T$; its response is $|\mathrm{sinc}(fT)|$, which
falls to half at $fT \approx 0.60$. `examples/morse_bandwidth.rs` tried
$c$ = 1.0, 0.8, 0.65 and 0.5 from 10 to 50 wpm, with the SNR scaled so
every speed gets the same energy per dit as 20 wpm:

| wpm | SNR | fixed 40 Hz | c = 1 | c = 0.8 | c = 0.65 | c = 0.5 |
| --- | --- | --- | --- | --- | --- | --- |
| 10 | -12.0 dB | 45.4% | 3.3% | 1.2% | 0.8% | 1.5% |
| 10 | -14.0 dB | 100% | 92.1% | 82.3% | 60.0% | 43.5% |
| 20 | -9.0 dB | 7.5% | 1.0% | 0.6% | 0.2% | 5.2% |
| 20 | -11.0 dB | 38.3% | 16.2% | 7.9% | 3.3% | 9.8% |
| 35 | -6.6 dB | 5.0% | 2.1% | 1.0% | 0.4% | 3.8% |
| 35 | -8.6 dB | 25.0% | 19.4% | 10.6% | 5.8% | 10.8% |
| 50 | -5.0 dB | 0.6% | 1.5% | 0.2% | 0.4% | 1.9% |
| 50 | -7.0 dB | 7.3% | 10.6% | 5.8% | 3.1% | 7.7% |

0.65 wins nearly everywhere, close to the matched filter's 0.60. Narrower
than that, at 0.5, the filter's own response to a dit is longer than the
dit, and gaps start to fill in.

When the speed changes inside a recording, the second filter is matched to
the fastest stretch (the 10th percentile of the tracked dit), so a burst
of fast sending is not blurred; the slow stretches then get a filter a
little wider than they need.

On the 20 wpm curve in the README this took -10 dB from 20% of characters
wrong to 2.2%, and -12 dB from 75% to 25%.

### Following a drifting transmitter

An 11 Hz filter has a cost: a transmitter that drifts as it warms walks
out of it. At 1 Hz/s the tone moves 30 Hz over the 30-second test
exchange, and with the two passes held at the tone found for the whole
recording almost half the characters came out wrong.

`track_tone` follows the tone instead. It looks at two-second windows a
second apart. It starts from the middle window, searched within 120 Hz of
the tone found for the whole recording, and walks out to both ends, each
window searched within 30 Hz of its neighbour's tone, so it follows a
slide and does not jump to a neighbouring signal. A window whose peak does
not stand four times above the band's median keeps the previous tone, and
a three-point median smooths the result. The mixer in both detection
passes then slides along straight lines between the points.
`examples/morse_drift.rs`, 10 seeds:

| drift | over the message | 0 dB tracked | 0 dB fixed | -6 dB tracked | -6 dB fixed | -9 dB tracked | -9 dB fixed |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 0 Hz/s | 0 Hz | 0.0% | 0.0% | 0.0% | 0.0% | 0.2% | 0.0% |
| 0.5 Hz/s | 15 Hz | 0.0% | 0.0% | 0.0% | 0.0% | 0.0% | 1.0% |
| 1 Hz/s | 30 Hz | 0.0% | 81.9% | 0.0% | 47.9% | 0.4% | 48.3% |
| 2 Hz/s | 60 Hz | 0.0% | 78.7% | 0.0% | 94.2% | 0.0% | 97.1% |
| 4 Hz/s | 120 Hz | 0.0% | 98.8% | 0.0% | 100.0% | 0.2% | 100.0% |

With no drift, tracking costs one character in 250 at -9 dB, where noise
sometimes moves a window's peak a few hertz.

The first version walked from the start of the recording, searching the
first window around the whole-recording tone. For a slide that tone is
the middle of it, half the slide away from where the message begins, and
one seed in ten at 2 Hz/s lost its first three words (2.3% at 0 dB). Starting
from the middle fixed that, but at 4 Hz/s the averaged spectrum is so flat
that the whole-recording peak can land anywhere along the slide, and the
30 Hz search from it missed (36%). Searching the starting window four times
as wide fixed both.

What is left: copy is now clean to -8 dB and usable to about -11 dB.
Before the first filter change about half of the remaining errors fell in
the first and last words, where the threshold levels and the speed trackers
have the least history. After the 40 Hz filter the excess was smaller: at -9 dB
26 of 69 edits (38%) fall in those two words, which are a quarter of the
text, and at -10 dB 73 of 203 (36%), 20 seeds each. The errors are now
mostly spread through the message, which points at the detector rather
than the edges. The next steps: a squelch for stretches with no keying, a filter width that
follows the sending speed and soft decisions, each measured the same way.
(A locally tracked threshold came next; see Fading below.)

### Fading

`channel::fade` models slow fading (QSB) the way the HF channel
simulators do for a single path: the gain is the magnitude of a complex
Gaussian process low-passed to the fade rate, which makes it Rayleigh
distributed. It is scaled to unit mean power, so the SNR is the average
over the message; inside a fade it is far lower. The gain is made at
100 Hz and interpolated, since the fades are much slower than that.
`examples/morse_fading.rs`, the exchange at 20 wpm, 10 seeds. Before the
change below:

| fading | 20 dB | 10 dB | 0 dB | -6 dB |
| --- | --- | --- | --- | --- |
| none | 0.0% | 0.0% | 0.0% | 0.0% |
| 0.1 Hz | 2.7% | 4.6% | 6.7% | 24.0% |
| 0.5 Hz | 46.0% | 46.2% | 47.5% | 50.4% |
| 2 Hz | 83.3% | 84.6% | 85.2% | 86.0% |

At 0.5 Hz the error rate hardly depended on the noise: nearly half the
text was lost at 20 dB. Printing the detected runs for one seed at 30 dB
showed why. The tone level only moved while the key was down, so after a
strong peak it stayed high; every mark in the next fade fell under the
threshold, never pulled the level down, and 11 seconds of keying went
missing at once.

The threshold now uses the lower of that tracked level and a local one,
the 80th percentile of the frame magnitudes within a second either side
(keying fills about half the time, so that sits on the marks). The local
level is held at least 2.5 times the noise and a quarter of the tracked
level, so a gap between words, or on a clean recording the filter's
ringing, cannot pull the threshold down into nothing. After:

| fading | 20 dB | 10 dB | 0 dB | -6 dB |
| --- | --- | --- | --- | --- |
| none | 0.0% | 0.0% | 0.0% | 0.0% |
| 0.1 Hz | 1.7% | 2.9% | 7.1% | 25.4% |
| 0.5 Hz | 37.3% | 37.1% | 40.4% | 44.0% |
| 2 Hz | 75.8% | 76.0% | 76.9% | 80.4% |

It also helps in plain noise, where the tracked level drifts with noise
peaks: -11 dB from 7.4% to 6.5%, -12 dB from 24% to 18%, -13 dB from 79%
to 66%. The missing stretches are gone, but fading still costs a lot.
What is left is in the marks themselves: on the slope into a fade a dit
comes out 30 ms long and the gap after it 80 ms, so characters split and
merge.

A second look at one seed at 20 dB found 106 marks where the clean signal
has 128: whole dits were still missing inside fades, because a percentile
over two seconds cannot fall as fast as the signal does. So a third level
joined the other two, one that follows the signal itself. The magnitudes
are averaged over 10 ms, then run through a peak follower forwards and
another backwards, each jumping up at once and falling back with a 150 ms
time constant, and each frame takes the higher of the two. Next to a mark
one of them is always on it, so clean keying keeps its timing to the
millisecond; inside a fade both have come down within a fraction of a
second. Since 10 ms averages of noise alone peak higher than single
frames, this level is held at 3 times a noise estimate taken from the
20th percentile of all frames (for Rayleigh magnitudes the mean is 1.876
times the 20th percentile). The threshold uses the lowest of the three
levels:

| fading | 20 dB | 10 dB | 0 dB | -6 dB |
| --- | --- | --- | --- | --- |
| none | 0.0% | 0.0% | 0.0% | 0.0% |
| 0.1 Hz | 0.6% | 1.7% | 7.7% | 24.4% |
| 0.5 Hz | 4.4% | 6.2% | 19.0% | 37.1% |
| 2 Hz | 31.7% | 32.7% | 37.3% | 61.3% |

The plain-noise curve did not get worse anywhere and -10 dB went from
2.1% to 1.8%. A 100 ms release followed fades better still (2 Hz at 20 dB:
16%) but let noise through at -8 dB, and a follower that took the lower
of its two directions stretched the last dah of a clean message by 4 ms.
2 Hz fading, where the signal can drop out inside one character, is what
is left.

### Squelch

Given noise alone, the decoder used to spell it out: 20 seconds of white
noise came back as several hundred random letters. `signal_present` now
runs first. It averages spectra within 250 Hz of the tone, as `find_tone`
does, and asks whether the strongest bin stands above the band's median
by more than chance allows. Averaged over n spectra, each bin's noise
level has a spread of about 1/sqrt(n) of its mean, so the limit is
1 + 9/sqrt(n) as a power ratio: 1.6 for 30 seconds, 3.3 for two, 4.4 for
one. Out of 1000 noise-only seeds at each of 1, 2, 5 and 30 seconds,
none opened it. A keyed signal the decoder copies stands far above: 50
characters at -12 dB reach about 14, "CQ" alone about 9.

It judges the whole recording. A short message in a long recording still
opens it easily (9.5 seconds of keying at -10 dB in a minute of noise
stands at 4.5 against a limit of 1.4), but then the decoder spells out
the noise on either side as well: at 0 dB that message comes back clean
in a 12-second recording and buried in 300 characters of noise in a
60-second one. Gating each stretch of a recording on its own is the next
step.

### Long recordings

`examples/morse_long_recording.rs` puts "CQ CQ DE VE3XYZ K", about ten
seconds of keying, in the middle of recordings of different lengths,
with noise throughout, and counts every character decoded out of the
noise on either side as an error (10 seeds, capped at 100% per
recording):

| SNR | 12 s | 30 s | 60 s | 120 s |
| --- | --- | --- | --- | --- |
| 10 dB | 0.0% | 0.0% | 0.0% | 0.0% |
| 0 dB | 0.0% | 100.0% | 100.0% | 100.0% |
| -6 dB | 0.0% | 100.0% | 100.0% | 100.0% |

Every test before this one framed its message in half a second of noise,
so the decoder had never been asked to sit through a long stretch with
nothing in it. At 0 dB it fills that stretch with letters.

## PNG output

Pictures are written by the crate itself. Scanlines go unfiltered into a
zlib stream compressed with LZ77 (hash chains over a 32 KiB window, greedy
matching, up to 64 candidates per position) and deflate's fixed Huffman
codes. For the flat colours of charts and waterfalls this is nearly all of
the gain a full encoder would give: the error-rate chart is 13 KB, against
864 KB uncompressed. Data that does not shrink goes out as stored blocks.
CRC-32 and Adler-32 are computed with their standard check values tested.
