//! A small PNG writer for the waterfalls, plots and decoded pictures.
//!
//! Scanlines are written unfiltered and compressed by the crate's own
//! deflate encoder. The pictures this crate draws are flat colour with thin
//! lines, which LZ77 shrinks well without PNG's prediction filters.

use std::io::{self, Write};

use super::checksum::Crc32;
use super::deflate;

/// How the bytes of each pixel are laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorType {
    /// One byte per pixel, 0 black to 255 white.
    Gray,
    /// Three bytes per pixel: red, green, blue.
    Rgb,
}

impl ColorType {
    fn bytes_per_pixel(self) -> usize {
        match self {
            ColorType::Gray => 1,
            ColorType::Rgb => 3,
        }
    }

    fn code(self) -> u8 {
        match self {
            ColorType::Gray => 0,
            ColorType::Rgb => 2,
        }
    }
}

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];

fn chunk(w: &mut impl Write, kind: &[u8; 4], data: &[u8]) -> io::Result<()> {
    let len = u32::try_from(data.len()).map_err(|_| io::Error::other("PNG chunk over 4 GiB"))?;
    w.write_all(&len.to_be_bytes())?;
    let mut crc = Crc32::new();
    crc.update(kind);
    crc.update(data);
    w.write_all(kind)?;
    w.write_all(data)?;
    w.write_all(&crc.finish().to_be_bytes())
}

/// Writes an 8-bit image. `pixels` holds `height` rows of `width` pixels,
/// top row first, laid out as `color` says.
///
/// # Panics
///
/// If `pixels` is not exactly `width * height` pixels long, or either side is
/// zero.
pub fn write(w: &mut impl Write, width: u32, height: u32, color: ColorType, pixels: &[u8]) -> io::Result<()> {
    assert!(width > 0 && height > 0, "a PNG needs at least one pixel");
    let row = width as usize * color.bytes_per_pixel();
    assert_eq!(
        pixels.len(),
        row * height as usize,
        "pixel buffer does not match {width}x{height}"
    );

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    // Bit depth 8, colour type, deflate, adaptive filtering, no interlace.
    ihdr.extend_from_slice(&[8, color.code(), 0, 0, 0]);

    // Each scanline starts with its filter type; 0 means "none".
    let mut raw = Vec::with_capacity((row + 1) * height as usize);
    for line in pixels.chunks_exact(row) {
        raw.push(0);
        raw.extend_from_slice(line);
    }

    w.write_all(&SIGNATURE)?;
    chunk(w, b"IHDR", &ihdr)?;
    chunk(w, b"IDAT", &deflate::zlib(&raw))?;
    chunk(w, b"IEND", &[])
}

#[cfg(test)]
mod tests {
    use super::super::checksum::crc32;
    use super::*;

    /// Reads back what `write` produced: checks every CRC, inflates the image
    /// data (which checks the Adler-32) and strips the filter bytes.
    fn read_back(png: &[u8]) -> (u32, u32, u8, Vec<u8>) {
        assert_eq!(&png[..8], &SIGNATURE);
        let mut at = 8;
        let (mut width, mut height, mut color) = (0, 0, 0);
        let mut zlib = Vec::new();
        while at < png.len() {
            let len = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
            let kind = &png[at + 4..at + 8];
            let data = &png[at + 8..at + 8 + len];
            let crc = u32::from_be_bytes(png[at + 8 + len..at + 12 + len].try_into().unwrap());
            assert_eq!(crc, crc32(&png[at + 4..at + 8 + len]), "bad CRC on {kind:?}");
            match kind {
                b"IHDR" => {
                    width = u32::from_be_bytes(data[0..4].try_into().unwrap());
                    height = u32::from_be_bytes(data[4..8].try_into().unwrap());
                    color = data[9];
                }
                b"IDAT" => zlib.extend_from_slice(data),
                b"IEND" => assert_eq!(len, 0),
                other => panic!("unexpected chunk {other:?}"),
            }
            at += 12 + len;
        }
        let raw = super::super::deflate::inflate(&zlib);
        let bpp = if color == 2 { 3 } else { 1 };
        let row = width as usize * bpp;
        let mut pixels = Vec::new();
        for line in raw.chunks_exact(row + 1) {
            assert_eq!(line[0], 0);
            pixels.extend_from_slice(&line[1..]);
        }
        (width, height, color, pixels)
    }

    #[test]
    fn gray_image_round_trips() {
        let pixels: Vec<u8> = (0..12 * 5).map(|i| (i * 4) as u8).collect();
        let mut png = Vec::new();
        write(&mut png, 12, 5, ColorType::Gray, &pixels).unwrap();
        assert_eq!(read_back(&png), (12, 5, 0, pixels));
    }

    #[test]
    fn rgb_image_round_trips() {
        let pixels: Vec<u8> = (0..7 * 3 * 3).map(|i| (255 - i) as u8).collect();
        let mut png = Vec::new();
        write(&mut png, 7, 3, ColorType::Rgb, &pixels).unwrap();
        assert_eq!(read_back(&png), (7, 3, 2, pixels));
    }

    #[test]
    fn large_image_round_trips() {
        // 270,300 bytes of scanlines with a 251-byte repeat across rows.
        let pixels: Vec<u8> = (0..300 * 300 * 3).map(|i| (i % 251) as u8).collect();
        let mut png = Vec::new();
        write(&mut png, 300, 300, ColorType::Rgb, &pixels).unwrap();
        let (_, _, _, back) = read_back(&png);
        assert_eq!(back, pixels);
    }

    #[test]
    fn file_ends_with_the_standard_iend_chunk() {
        let mut png = Vec::new();
        write(&mut png, 1, 1, ColorType::Gray, &[128]).unwrap();
        assert_eq!(
            &png[png.len() - 12..],
            &[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]
        );
    }

    #[test]
    #[should_panic(expected = "does not match")]
    fn wrong_buffer_length_panics() {
        let mut png = Vec::new();
        let _ = write(&mut png, 4, 4, ColorType::Gray, &[0; 15]);
    }
}
