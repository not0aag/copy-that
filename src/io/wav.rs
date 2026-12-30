//! RIFF/WAVE files.
//!
//! Reading takes integer PCM at 8, 16, 24 or 32 bits and IEEE float at 32 or
//! 64 bits: between them, what receivers, SDR programs and audio editors
//! record (Audacity and SDR# default to 32-bit float). Other sample formats
//! are refused with an error that names them, rather than guessed at.
//! Writing is always 16-bit PCM.

use std::fmt;
use std::io::{self, Read, Write};

/// Sample rate and channel count of a PCM stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Format {
    /// Samples per second, per channel.
    pub sample_rate: u32,
    /// Interleaved channels; 1 for mono.
    pub channels: u16,
}

/// A decoded WAV file. Samples are interleaved by channel and scaled to
/// [-1, 1).
#[derive(Debug, Clone, PartialEq)]
pub struct Wav {
    /// Rate and channel layout.
    pub format: Format,
    /// Interleaved samples.
    pub samples: Vec<f32>,
}

impl Wav {
    /// Averages the channels into one, which is what a receiver's audio
    /// output is anyway when someone records it as stereo.
    pub fn to_mono(&self) -> Vec<f32> {
        let n = self.format.channels as usize;
        if n == 1 {
            return self.samples.clone();
        }
        self.samples
            .chunks_exact(n)
            .map(|frame| frame.iter().sum::<f32>() / n as f32)
            .collect()
    }
}

/// Why a file could not be read as WAV.
#[derive(Debug)]
pub enum WavError {
    /// The underlying reader failed.
    Io(io::Error),
    /// The first twelve bytes are not `RIFF....WAVE`.
    NotRiffWave,
    /// No `fmt ` chunk before the `data` chunk.
    MissingFormat,
    /// No `data` chunk.
    MissingData,
    /// The format chunk describes a sample format this reader does not take.
    Unsupported {
        /// WAVE format tag (1 is PCM, 3 is IEEE float).
        format_tag: u16,
        /// Bits per sample.
        bits: u16,
    },
    /// The format chunk is internally inconsistent (zero channels or rate).
    BadFormat,
}

impl fmt::Display for WavError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WavError::Io(e) => write!(f, "reading WAV: {e}"),
            WavError::NotRiffWave => f.write_str("not a RIFF/WAVE file"),
            WavError::MissingFormat => f.write_str("WAV has no fmt chunk before its data"),
            WavError::MissingData => f.write_str("WAV has no data chunk"),
            WavError::Unsupported { format_tag, bits } => {
                write!(
                    f,
                    "WAV format tag {format_tag} with {bits}-bit samples; only 8/16/24/32-bit PCM and 32/64-bit float are read"
                )
            }
            WavError::BadFormat => f.write_str("WAV fmt chunk has zero channels or zero sample rate"),
        }
    }
}

impl std::error::Error for WavError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            WavError::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for WavError {
    fn from(e: io::Error) -> Self {
        WavError::Io(e)
    }
}

const PCM: u16 = 1;
const FLOAT: u16 = 3;
const EXTENSIBLE: u16 = 0xFFFE;

/// How one sample is stored.
#[derive(Debug, Clone, Copy)]
enum Encoding {
    /// Integer PCM of this many bytes. One-byte samples are unsigned with
    /// 128 as zero; wider ones are signed.
    Int(usize),
    /// IEEE float of this many bytes, 4 or 8.
    Float(usize),
}

impl Encoding {
    fn from_tag(tag: u16, bits: u16) -> Option<Self> {
        match (tag, bits) {
            (PCM, 8 | 16 | 24 | 32) => Some(Encoding::Int(bits as usize / 8)),
            (FLOAT, 32 | 64) => Some(Encoding::Float(bits as usize / 8)),
            _ => None,
        }
    }

    fn bytes(self) -> usize {
        match self {
            Encoding::Int(n) | Encoding::Float(n) => n,
        }
    }

    /// One sample, scaled so integer full scale is [-1, 1).
    fn sample(self, b: &[u8]) -> f32 {
        match self {
            Encoding::Int(1) => (b[0] as f32 - 128.0) / 128.0,
            Encoding::Int(n) => {
                // Put the bytes at the top of an i32 so the sign comes along,
                // then scale by the full 32-bit range.
                let mut word = [0u8; 4];
                word[4 - n..].copy_from_slice(b);
                i32::from_le_bytes(word) as f32 / 2_147_483_648.0
            }
            Encoding::Float(4) => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            Encoding::Float(_) => f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]) as f32,
        }
    }
}

/// Reads a whole WAV file.
///
/// Chunks other than `fmt ` and `data` (LIST, cue, bext from broadcast
/// recorders) are skipped. A `data` chunk whose declared size runs past the end
/// of the file is read up to the end, because recorders that are killed
/// mid-recording leave exactly that.
pub fn read(mut r: impl Read) -> Result<Wav, WavError> {
    let mut header = [0u8; 12];
    r.read_exact(&mut header).map_err(|e| match e.kind() {
        io::ErrorKind::UnexpectedEof => WavError::NotRiffWave,
        _ => WavError::Io(e),
    })?;
    if &header[0..4] != b"RIFF" || &header[8..12] != b"WAVE" {
        return Err(WavError::NotRiffWave);
    }

    let mut format = None;
    loop {
        let mut chunk = [0u8; 8];
        match r.read_exact(&mut chunk) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Err(WavError::MissingData),
            Err(e) => return Err(e.into()),
        }
        let id = [chunk[0], chunk[1], chunk[2], chunk[3]];
        let size = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]) as u64;
        match &id {
            b"fmt " => {
                let mut body = vec![0u8; size as usize];
                r.read_exact(&mut body)?;
                if body.len() < 16 {
                    return Err(WavError::BadFormat);
                }
                let le16 = |i: usize| u16::from_le_bytes([body[i], body[i + 1]]);
                let mut tag = le16(0);
                let channels = le16(2);
                let sample_rate = u32::from_le_bytes([body[4], body[5], body[6], body[7]]);
                let bits = le16(14);
                // WAVE_FORMAT_EXTENSIBLE keeps the real tag in the first two
                // bytes of the sub-format GUID.
                if tag == EXTENSIBLE && body.len() >= 26 {
                    tag = le16(24);
                }
                let Some(encoding) = Encoding::from_tag(tag, bits) else {
                    return Err(WavError::Unsupported { format_tag: tag, bits });
                };
                if channels == 0 || sample_rate == 0 {
                    return Err(WavError::BadFormat);
                }
                format = Some((Format { sample_rate, channels }, encoding));
                if size % 2 == 1 {
                    r.read_exact(&mut [0u8; 1])?;
                }
            }
            b"data" => {
                let (format, encoding) = format.ok_or(WavError::MissingFormat)?;
                let mut bytes = Vec::new();
                r.take(size).read_to_end(&mut bytes)?;
                let samples = bytes
                    .chunks_exact(encoding.bytes())
                    .map(|b| encoding.sample(b))
                    .collect();
                return Ok(Wav { format, samples });
            }
            _ => {
                // Chunks are padded to an even length.
                let skip = size + (size % 2);
                io::copy(&mut (&mut r).take(skip), &mut io::sink())?;
            }
        }
    }
}

/// Writes mono samples as 16-bit PCM.
///
/// Samples outside [-1, 1] are clipped, the same thing a sound card does.
/// Rounding is to nearest, so a write followed by a read changes a sample by at
/// most half a step (1/65536).
pub fn write_mono(mut w: impl Write, sample_rate: u32, samples: &[f32]) -> io::Result<()> {
    let data_len = u32::try_from(samples.len() * 2)
        .ok()
        .filter(|n| *n <= u32::MAX - 36)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "too many samples for one WAV file"))?;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&PCM.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        let q = (s * 32768.0).round().clamp(-32768.0, 32767.0) as i16;
        out.extend_from_slice(&q.to_le_bytes());
    }
    w.write_all(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = id.to_vec();
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(body);
        if body.len() % 2 == 1 {
            out.push(0);
        }
        out
    }

    fn fmt_body(tag: u16, channels: u16, rate: u32, bits: u16) -> Vec<u8> {
        let block = channels * bits / 8;
        let mut b = Vec::new();
        b.extend_from_slice(&tag.to_le_bytes());
        b.extend_from_slice(&channels.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * block as u32).to_le_bytes());
        b.extend_from_slice(&block.to_le_bytes());
        b.extend_from_slice(&bits.to_le_bytes());
        b
    }

    fn riff(chunks: &[Vec<u8>]) -> Vec<u8> {
        let body: Vec<u8> = chunks.concat();
        let mut out = b"RIFF".to_vec();
        out.extend_from_slice(&(4 + body.len() as u32).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(&body);
        out
    }

    fn pcm(samples: &[i16]) -> Vec<u8> {
        samples.iter().flat_map(|s| s.to_le_bytes()).collect()
    }

    #[test]
    fn reads_mono_pcm_and_scales_to_unit_range() {
        let file = riff(&[
            chunk(b"fmt ", &fmt_body(1, 1, 8000, 16)),
            chunk(b"data", &pcm(&[0, 16384, -32768])),
        ]);
        let wav = read(&file[..]).unwrap();
        assert_eq!(
            wav.format,
            Format {
                sample_rate: 8000,
                channels: 1
            }
        );
        assert_eq!(wav.samples, vec![0.0, 0.5, -1.0]);
    }

    #[test]
    fn skips_unknown_chunks_including_odd_sized_ones() {
        let file = riff(&[
            chunk(b"fmt ", &fmt_body(1, 1, 11025, 16)),
            chunk(b"LIST", b"INFOabc"),
            chunk(b"data", &pcm(&[100])),
        ]);
        let wav = read(&file[..]).unwrap();
        assert_eq!(wav.samples.len(), 1);
    }

    #[test]
    fn stereo_is_averaged_to_mono() {
        let file = riff(&[
            chunk(b"fmt ", &fmt_body(1, 2, 48000, 16)),
            chunk(b"data", &pcm(&[16384, 0, -16384, -16384])),
        ]);
        let wav = read(&file[..]).unwrap();
        assert_eq!(wav.to_mono(), vec![0.25, -0.5]);
    }

    #[test]
    fn truncated_data_chunk_returns_what_is_there() {
        let mut data = chunk(b"data", &pcm(&[1, 2, 3, 4]));
        data.truncate(data.len() - 3); // a recorder killed mid-write
        let file = riff(&[chunk(b"fmt ", &fmt_body(1, 1, 8000, 16)), data]);
        assert_eq!(read(&file[..]).unwrap().samples.len(), 2);
    }

    #[test]
    fn mu_law_wav_is_refused_by_name() {
        // G.711 mu-law, tag 7: telephone recordings. Not read, and the error
        // says what the file is.
        let file = riff(&[chunk(b"fmt ", &fmt_body(7, 1, 8000, 8)), chunk(b"data", &[0; 4])]);
        match read(&file[..]) {
            Err(WavError::Unsupported { format_tag: 7, bits: 8 }) => {}
            other => panic!("expected Unsupported, got {other:?}"),
        }
    }

    #[test]
    fn data_before_fmt_is_an_error() {
        let file = riff(&[chunk(b"data", &pcm(&[1])), chunk(b"fmt ", &fmt_body(1, 1, 8000, 16))]);
        assert!(matches!(read(&file[..]), Err(WavError::MissingFormat)));
    }

    #[test]
    fn random_bytes_are_not_a_wav() {
        assert!(matches!(
            read(&b"ID3\x04\x00 not audio"[..]),
            Err(WavError::NotRiffWave)
        ));
        assert!(matches!(read(&b"RI"[..]), Err(WavError::NotRiffWave)));
    }

    #[test]
    fn write_then_read_round_trips_within_half_a_step() {
        let samples: Vec<f32> = (0..1000).map(|i| ((i as f32) * 0.0137).sin() * 0.9).collect();
        let mut file = Vec::new();
        write_mono(&mut file, 8000, &samples).unwrap();
        let back = read(&file[..]).unwrap();
        assert_eq!(
            back.format,
            Format {
                sample_rate: 8000,
                channels: 1
            }
        );
        for (a, b) in samples.iter().zip(&back.samples) {
            assert!((a - b).abs() <= 0.5 / 32768.0 + f32::EPSILON, "{a} vs {b}");
        }
    }

    #[test]
    fn full_scale_input_clips_instead_of_wrapping() {
        let mut file = Vec::new();
        write_mono(&mut file, 8000, &[1.5, -1.5]).unwrap();
        let back = read(&file[..]).unwrap();
        assert_eq!(back.samples, vec![32767.0 / 32768.0, -1.0]);
    }

    #[test]
    fn every_integer_width_reads_to_the_same_values() {
        let values = [0.0f64, 0.5, -0.5, -1.0, 0.25];
        let encode = |bits: u16| -> Vec<u8> {
            let mut out = Vec::new();
            for &v in &values {
                match bits {
                    8 => out.push((128.0 + v * 128.0) as u8),
                    _ => {
                        let n = bits as usize / 8;
                        let x = (v * (1i64 << (bits - 1)) as f64) as i64;
                        out.extend_from_slice(&x.to_le_bytes()[..n]);
                    }
                }
            }
            out
        };
        for bits in [8, 16, 24, 32] {
            let file = riff(&[
                chunk(b"fmt ", &fmt_body(1, 1, 8000, bits)),
                chunk(b"data", &encode(bits)),
            ]);
            let wav = read(&file[..]).unwrap_or_else(|e| panic!("{bits}-bit: {e}"));
            let got: Vec<f64> = wav.samples.iter().map(|&x| x as f64).collect();
            assert_eq!(got, values, "{bits}-bit");
        }
    }

    #[test]
    fn float_wav_is_read_at_both_widths() {
        let values = [0.0f32, 0.75, -0.125, 1.5];
        let f32_bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        let f64_bytes: Vec<u8> = values.iter().flat_map(|&v| (v as f64).to_le_bytes()).collect();
        for (bits, data) in [(32, f32_bytes), (64, f64_bytes)] {
            let file = riff(&[chunk(b"fmt ", &fmt_body(3, 1, 48000, bits)), chunk(b"data", &data)]);
            assert_eq!(read(&file[..]).expect("float WAV").samples, values, "{bits}-bit float");
        }
    }

    #[test]
    fn extensible_float_is_read() {
        // WAVE_FORMAT_EXTENSIBLE with the float sub-format, as Audacity and
        // most DAWs write multichannel float files.
        let mut body = fmt_body(0xFFFE, 2, 44100, 32);
        body.extend_from_slice(&22u16.to_le_bytes());
        body.extend_from_slice(&32u16.to_le_bytes());
        body.extend_from_slice(&3u32.to_le_bytes());
        body.extend_from_slice(&3u16.to_le_bytes());
        body.extend_from_slice(&[0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71]);
        let data: Vec<u8> = [0.5f32, -0.5, 0.25, 0.75]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let wav = read(&riff(&[chunk(b"fmt ", &body), chunk(b"data", &data)])[..]).expect("extensible");
        assert_eq!(wav.to_mono(), vec![0.0, 0.5]);
    }
}
