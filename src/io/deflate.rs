//! A deflate compressor for the PNG writer: LZ77 matching over a 32 KiB
//! window, coded with deflate's fixed Huffman tables.
//!
//! Fixed tables give up some of the ratio that per-block dynamic tables
//! would win, but charts and waterfalls are mostly long runs of one colour,
//! and on those plain LZ77 already does nearly all of the work.

use super::checksum::adler32;

const WINDOW: usize = 32 * 1024;
const MIN_MATCH: usize = 3;
const MAX_MATCH: usize = 258;
const MAX_CHAIN: usize = 64;
const HASH_BITS: u32 = 15;

const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145,
    8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13,
];

/// Writes bits least significant first, as deflate packs them.
struct Bits {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl Bits {
    fn put(&mut self, value: u32, count: u32) {
        self.acc |= u64::from(value) << self.n;
        self.n += count;
        while self.n >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }

    /// Huffman codes are defined most significant bit first.
    fn put_code(&mut self, code: u32, len: u32) {
        self.put(code.reverse_bits() >> (32 - len), len);
    }

    fn finish(mut self) -> Vec<u8> {
        if self.n > 0 {
            self.out.push(self.acc as u8);
        }
        self.out
    }
}

/// The fixed literal/length code for symbol `s` (0 to 287), as (code, bits).
fn fixed_litlen(s: u16) -> (u32, u32) {
    let s = u32::from(s);
    match s {
        0..=143 => (0x30 + s, 8),
        144..=255 => (0x190 + s - 144, 9),
        256..=279 => (s - 256, 7),
        _ => (0xC0 + s - 280, 8),
    }
}

fn put_length(bits: &mut Bits, len: usize) {
    let i = LENGTH_BASE
        .iter()
        .rposition(|&b| usize::from(b) <= len)
        .expect("match of at least 3");
    let (code, n) = fixed_litlen(257 + i as u16);
    bits.put_code(code, n);
    bits.put((len - usize::from(LENGTH_BASE[i])) as u32, u32::from(LENGTH_EXTRA[i]));
}

fn put_distance(bits: &mut Bits, dist: usize) {
    let i = DIST_BASE
        .iter()
        .rposition(|&b| usize::from(b) <= dist)
        .expect("distance of at least 1");
    bits.put_code(i as u32, 5);
    bits.put((dist - usize::from(DIST_BASE[i])) as u32, u32::from(DIST_EXTRA[i]));
}

fn hash(data: &[u8], i: usize) -> usize {
    let v = u32::from(data[i]) << 16 | u32::from(data[i + 1]) << 8 | u32::from(data[i + 2]);
    (v.wrapping_mul(0x9E37_79B1) >> (32 - HASH_BITS)) as usize
}

/// One fixed-Huffman deflate block holding all of `data`.
fn deflate_fixed(data: &[u8]) -> Vec<u8> {
    let mut bits = Bits {
        out: Vec::with_capacity(data.len() / 4 + 16),
        acc: 0,
        n: 0,
    };
    bits.put(1, 1); // last block
    bits.put(1, 2); // fixed Huffman
    let mut head = vec![usize::MAX; 1 << HASH_BITS];
    let mut prev = vec![usize::MAX; WINDOW];
    let insert = |head: &mut Vec<usize>, prev: &mut Vec<usize>, i: usize| {
        if i + MIN_MATCH <= data.len() {
            let h = hash(data, i);
            prev[i % WINDOW] = head[h];
            head[h] = i;
        }
    };
    let mut i = 0;
    while i < data.len() {
        let mut best = (0, 0);
        if i + MIN_MATCH <= data.len() {
            let limit = (data.len() - i).min(MAX_MATCH);
            let mut cand = head[hash(data, i)];
            let mut chain = 0;
            while cand != usize::MAX && i - cand <= WINDOW && chain < MAX_CHAIN {
                let len = data[cand..]
                    .iter()
                    .zip(&data[i..i + limit])
                    .take_while(|(a, b)| a == b)
                    .count();
                if len > best.0 {
                    best = (len, i - cand);
                    if len == limit {
                        break;
                    }
                }
                let next = prev[cand % WINDOW];
                if next == usize::MAX || next >= cand {
                    break;
                }
                cand = next;
                chain += 1;
            }
        }
        if best.0 >= MIN_MATCH {
            put_length(&mut bits, best.0);
            put_distance(&mut bits, best.1);
            for j in i..i + best.0 {
                insert(&mut head, &mut prev, j);
            }
            i += best.0;
        } else {
            let (code, n) = fixed_litlen(u16::from(data[i]));
            bits.put_code(code, n);
            insert(&mut head, &mut prev, i);
            i += 1;
        }
    }
    let (code, n) = fixed_litlen(256);
    bits.put_code(code, n);
    bits.finish()
}

/// Stored (uncompressed) blocks, for data LZ77 cannot shrink.
fn deflate_stored(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 5 * (data.len() / 65_535 + 1));
    let mut parts = data.chunks(65_535).peekable();
    if parts.peek().is_none() {
        out.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    }
    while let Some(part) = parts.next() {
        let len = part.len() as u16;
        out.push(u8::from(parts.peek().is_none()));
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(part);
    }
    out
}

/// A complete zlib stream for `data`: whichever of the compressed and the
/// stored encodings is shorter, with the header and Adler-32 trailer.
pub fn zlib(data: &[u8]) -> Vec<u8> {
    let fixed = deflate_fixed(data);
    let body = if fixed.len() < data.len() + 5 {
        fixed
    } else {
        deflate_stored(data)
    };
    let mut out = Vec::with_capacity(body.len() + 6);
    // CMF: deflate, 32 KiB window. FLG: check bits so CMF*256 + FLG is a
    // multiple of 31, no dictionary.
    out.extend_from_slice(&[0x78, 0x01]);
    out.extend_from_slice(&body);
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// A decoder for what `zlib` writes (stored and fixed-Huffman blocks), so
/// the tests can check the round trip without outside tools.
#[cfg(test)]
pub(crate) fn inflate(stream: &[u8]) -> Vec<u8> {
    assert_eq!(stream[0], 0x78);
    assert_eq!((u16::from(stream[0]) << 8 | u16::from(stream[1])) % 31, 0);
    let mut pos = 16usize; // bit position, past the two header bytes
    let bit = |pos: &mut usize| -> u32 {
        let b = u32::from(stream[*pos / 8] >> (*pos % 8)) & 1;
        *pos += 1;
        b
    };
    let read = |pos: &mut usize, n: u8| -> usize { (0..n).map(|i| (bit(pos) as usize) << i).sum() };
    let mut out: Vec<u8> = Vec::new();
    loop {
        let last = bit(&mut pos) == 1;
        match read(&mut pos, 2) {
            0 => {
                pos = pos.div_ceil(8) * 8;
                let at = pos / 8;
                let len = usize::from(u16::from_le_bytes([stream[at], stream[at + 1]]));
                assert_eq!(len as u16, !u16::from_le_bytes([stream[at + 2], stream[at + 3]]));
                out.extend_from_slice(&stream[at + 4..at + 4 + len]);
                pos = (at + 4 + len) * 8;
            }
            1 => loop {
                // Read the fixed code one bit at a time, most significant first.
                let mut code = 0u32;
                let mut len = 0;
                let sym = loop {
                    code = code << 1 | bit(&mut pos);
                    len += 1;
                    let hit = (0..288u16).find(|&s| fixed_litlen(s) == (code, len));
                    if let Some(s) = hit {
                        break s;
                    }
                    assert!(len < 9, "bad code");
                };
                match sym {
                    0..=255 => out.push(sym as u8),
                    256 => break,
                    _ => {
                        let i = usize::from(sym - 257);
                        let n = usize::from(LENGTH_BASE[i]) + read(&mut pos, LENGTH_EXTRA[i]);
                        let d = (0..5).fold(0usize, |acc, _| acc << 1 | bit(&mut pos) as usize);
                        let dist = usize::from(DIST_BASE[d]) + read(&mut pos, DIST_EXTRA[d]);
                        let start = out.len() - dist;
                        for k in 0..n {
                            out.push(out[start + k]);
                        }
                    }
                }
            },
            t => panic!("block type {t} not written by this encoder"),
        }
        if last {
            break;
        }
    }
    let at = pos.div_ceil(8);
    assert_eq!(
        u32::from_be_bytes(stream[at..at + 4].try_into().unwrap()),
        adler32(&out)
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::noise::Rng;

    fn round_trip(data: &[u8]) -> usize {
        let z = zlib(data);
        assert_eq!(inflate(&z), data);
        z.len()
    }

    #[test]
    fn empty_and_tiny_inputs() {
        round_trip(b"");
        round_trip(b"a");
        round_trip(b"abcabcabcabcabc");
    }

    #[test]
    fn runs_of_one_byte_shrink_to_almost_nothing() {
        let data = vec![14u8; 864_000];
        let n = round_trip(&data);
        // 3349 matches of 258 bytes at distance 1, about 13 bits each.
        assert!(n < 6000, "{n} bytes");
    }

    #[test]
    fn long_matches_and_distances_use_every_code() {
        // Repeats at many distances and lengths, so every length and distance
        // code and its extra bits get exercised.
        let mut rng = Rng::new(9);
        let mut data: Vec<u8> = (0..40_000).map(|_| (rng.uniform() * 4.0) as u8).collect();
        for d in [1usize, 2, 5, 9, 31, 200, 1500, 9000, 30_000] {
            let from = data.len() - d;
            for k in 0..300 {
                let b = data[from + k % d];
                data.push(b);
            }
        }
        round_trip(&data);
    }

    #[test]
    fn noise_falls_back_to_stored_blocks() {
        let mut rng = Rng::new(4);
        let data: Vec<u8> = (0..200_000).map(|_| (rng.uniform() * 256.0) as u8).collect();
        let n = round_trip(&data);
        assert!(n <= data.len() + 5 * 4 + 6, "{n} bytes for {} of noise", data.len());
    }

    #[test]
    fn every_literal_code_round_trips() {
        let data: Vec<u8> = (0..=255u8).collect();
        round_trip(&data);
    }
}
