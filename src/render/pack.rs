//! Pack an 8-bit grayscale canvas into the exact wire format the panel expects.
//!
//! PROTOCOL.md §"Image format": 400 × 300, 1 bit per pixel, packed row by row
//! from the top-left, **most significant bit first, 1 = white, 0 = black**.
//! 50 bytes per row, 15,000 bytes total. This must match, byte-for-byte, what
//! `Image.convert("1").tobytes()` produces in Pillow — the firmware and the
//! Python dev tooling both assume it.

/// Panel width in pixels.
pub const WIDTH: usize = 400;
/// Panel height in pixels.
pub const HEIGHT: usize = 300;
/// Bytes per row (`WIDTH / 8`, no padding — 400 is byte-aligned).
pub const ROW_BYTES: usize = WIDTH / 8;
/// Total screen size on the wire.
pub const SCREEN_BYTES: usize = ROW_BYTES * HEIGHT; // 15,000

/// Grayscale values at or above this are treated as white (bit = 1).
pub const WHITE_THRESHOLD: u8 = 128;

/// Pack a `WIDTH * HEIGHT` grayscale buffer (0 = black .. 255 = white) into
/// `SCREEN_BYTES` of 1bpp data.
///
/// Panics if `gray` is not exactly `WIDTH * HEIGHT` long — callers build it
/// from the fixed-size [`crate::render::canvas::Canvas`], so a wrong length is
/// a bug, not bad input.
pub fn pack(gray: &[u8]) -> [u8; SCREEN_BYTES] {
    assert_eq!(gray.len(), WIDTH * HEIGHT, "canvas is the wrong size");

    let mut out = [0u8; SCREEN_BYTES];
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            if gray[y * WIDTH + x] >= WHITE_THRESHOLD {
                // 1 = white. MSB first: x = 0 is bit 7 of the row's first byte.
                let byte = y * ROW_BYTES + (x / 8);
                let bit = 7 - (x % 8);
                out[byte] |= 1 << bit;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_white_is_all_ones() {
        let gray = vec![255u8; WIDTH * HEIGHT];
        let packed = pack(&gray);
        assert!(packed.iter().all(|&b| b == 0xFF));
        assert_eq!(packed.len(), 15_000);
    }

    #[test]
    fn all_black_is_all_zeros() {
        let gray = vec![0u8; WIDTH * HEIGHT];
        let packed = pack(&gray);
        assert!(packed.iter().all(|&b| b == 0x00));
    }

    #[test]
    fn threshold_is_half() {
        let mut gray = vec![0u8; WIDTH * HEIGHT];
        gray[0] = WHITE_THRESHOLD; // exactly 128 -> white
        gray[1] = WHITE_THRESHOLD - 1; // 127 -> black
        let packed = pack(&gray);
        // x=0 is bit 7, x=1 is bit 6; only x=0 should be set.
        assert_eq!(packed[0], 0b1000_0000);
    }

    #[test]
    fn leftmost_black_pixel_clears_the_top_bit() {
        // A fully white screen with one black pixel at (0,0): the first byte
        // loses its MSB (0xFF -> 0x7F), everything else stays white.
        let mut gray = vec![255u8; WIDTH * HEIGHT];
        gray[0] = 0;
        let packed = pack(&gray);
        assert_eq!(packed[0], 0x7F);
        assert!(packed[1..].iter().all(|&b| b == 0xFF));
    }

    #[test]
    fn msb_first_ordering_within_a_byte() {
        // Black pixels at x = 0,2,4,6 on row 0; white at 1,3,5,7.
        // Bits: 0=0 1=1 2=0 3=1 4=0 5=1 6=0 7=1 -> 0b0101_0101 = 0x55.
        let mut gray = vec![255u8; WIDTH * HEIGHT];
        for x in [0, 2, 4, 6] {
            gray[x] = 0;
        }
        let packed = pack(&gray);
        assert_eq!(packed[0], 0x55);
    }
}
