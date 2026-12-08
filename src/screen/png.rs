//! A minimal PNG writer for the screen previews.
//!
//! The bitmap is written as an 8 bit grayscale image, one byte per pixel, so
//! that any image viewer shows what the device would show.

use crate::screen::{SCREEN_HEIGHT, SCREEN_WIDTH, ScreenBitmap};

/// Write the bitmap as a PNG file.
pub fn write_png(bitmap: &ScreenBitmap) -> Result<Vec<u8>, String> {
    let mut raw = Vec::with_capacity(SCREEN_WIDTH * (SCREEN_HEIGHT + 1));
    for y in 0..SCREEN_HEIGHT {
        raw.push(0); // filter type "none" for the row
        for x in 0..SCREEN_WIDTH {
            raw.push(if bitmap.pixel(x, y) { 0xFF } else { 0x00 });
        }
    }

    let mut png = Vec::new();
    png.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);

    let mut header = Vec::new();
    header.extend_from_slice(&(SCREEN_WIDTH as u32).to_be_bytes());
    header.extend_from_slice(&(SCREEN_HEIGHT as u32).to_be_bytes());
    header.push(8); // bit depth
    header.push(0); // colour type: grayscale
    header.push(0); // compression: deflate
    header.push(0); // filter: adaptive
    header.push(0); // interlace: none
    chunk(&mut png, b"IHDR", &header);

    // The image data is stored uncompressed, so the zlib stream is a stored
    // deflate block with an adler32 checksum.
    let mut zlib = vec![0x78, 0x01];
    let mut offset = 0usize;
    while offset < raw.len() {
        let take = (raw.len() - offset).min(0xFFFF);
        let last = offset + take == raw.len();
        zlib.push(if last { 1 } else { 0 });
        zlib.extend_from_slice(&(take as u16).to_le_bytes());
        zlib.extend_from_slice(&(!(take as u16)).to_le_bytes());
        zlib.extend_from_slice(&raw[offset..offset + take]);
        offset += take;
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    chunk(&mut png, b"IDAT", &zlib);
    chunk(&mut png, b"IEND", &[]);

    Ok(png)
}

/// Append a PNG chunk with its length and checksum.
fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);

    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

/// The CRC-32 of the PNG (the CRC-32 of zlib with the polynomial reversed).
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// The adler32 checksum of the zlib stream.
fn adler32(data: &[u8]) -> u32 {
    let mut a = 1u32;
    let mut b = 0u32;
    for byte in data {
        a = (a + u32::from(*byte)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_png_starts_with_the_signature_and_ends_with_iend() {
        let bitmap = ScreenBitmap::new();
        let png = write_png(&bitmap).unwrap();

        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        assert!(png.windows(4).any(|window| window == b"IEND"));
    }

    #[test]
    fn the_crc_matches_the_known_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn the_adler_matches_the_known_value() {
        assert_eq!(adler32(b"123456789"), 0x091E_01DE);
    }
}
