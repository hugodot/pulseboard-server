//! PNG in and out, for previews and for comparing with the designs. The
//! device never sees a PNG.

use std::io;

use super::pack::{HEIGHT, ROW_BYTES, SCREEN_BYTES, WIDTH};

/// Encode a packed screen (the 15,000 wire bytes) as a 1-bit grayscale PNG.
/// The wire format and the PNG's pixel format are the same, so the bytes go
/// in as they are.
pub fn encode(screen: &[u8; SCREEN_BYTES]) -> Vec<u8> {
    encode_bits(screen, WIDTH as u32, HEIGHT as u32)
}

/// Encode any 1-bit image: rows of `ceil(width / 8)` bytes, 1 = white.
pub fn encode_bits(bits: &[u8], width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = ::png::Encoder::new(&mut out, width, height);
        encoder.set_color(::png::ColorType::Grayscale);
        encoder.set_depth(::png::BitDepth::One);
        let mut writer = encoder.write_header().expect("PNG header");
        writer.write_image_data(bits).expect("PNG data");
    }
    out
}

/// Decode a 400 × 300 PNG into the 15,000 wire bytes. Accepts the 1-bit
/// grayscale PNGs the designs are saved as.
pub fn decode(bytes: &[u8]) -> io::Result<[u8; SCREEN_BYTES]> {
    let mut reader = ::png::Decoder::new(io::Cursor::new(bytes)).read_info()?;
    let info = reader.info();
    let ok = info.width as usize == WIDTH
        && info.height as usize == HEIGHT
        && info.bit_depth == ::png::BitDepth::One
        && info.color_type == ::png::ColorType::Grayscale;
    if !ok {
        return Err(io::Error::other("expected a 400x300 1-bit grayscale PNG"));
    }
    let mut out = [0u8; SCREEN_BYTES];
    reader.next_frame(&mut out)?;
    debug_assert_eq!(out.len(), ROW_BYTES * HEIGHT);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let mut screen = [0xFFu8; SCREEN_BYTES];
        screen[0] = 0x7F;
        screen[14_999] = 0x55;
        assert_eq!(decode(&encode(&screen)).unwrap(), screen);
    }
}
