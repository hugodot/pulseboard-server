//! One module per screen layout, plus the selector that decides which one a
//! given request should see.
//!
//! The designed screens also live here as PNGs (`01_sales_today.png`, ...).

pub mod needs_help;
pub mod pairing;
pub mod sales;
pub mod selector;
pub mod support;

use std::fs::File;
use std::io::{self, BufReader};

use crate::render::pack::{HEIGHT, SCREEN_BYTES, WIDTH};

/// This folder. Baked in at build time, so it only works on the machine that
/// built the server.
const SCREENS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/render/screens");

/// Load the first PNG in this folder (by file name) as the 15,000 wire bytes.
///
/// The designs are saved as 400 × 300, 1-bit grayscale PNGs. That is already
/// the wire format (rows top to bottom, MSB first, 1 = white), so the decoded
/// pixels go out as they are.
pub fn first_image() -> io::Result<Vec<u8>> {
    let path = std::fs::read_dir(SCREENS_DIR)?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "png"))
        .min()
        .ok_or_else(|| io::Error::other("no .png in src/render/screens"))?;

    let mut reader = png::Decoder::new(BufReader::new(File::open(&path)?)).read_info()?;

    let info = reader.info();
    let is_wire_format = info.width as usize == WIDTH
        && info.height as usize == HEIGHT
        && info.bit_depth == png::BitDepth::One
        && info.color_type == png::ColorType::Grayscale;
    if !is_wire_format {
        return Err(io::Error::other(format!(
            "{} must be a 400x300 1-bit grayscale PNG",
            path.display()
        )));
    }

    let mut bytes = vec![0u8; SCREEN_BYTES];
    reader.next_frame(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_image_is_a_full_screen() {
        let bytes = first_image().unwrap();
        assert_eq!(bytes.len(), SCREEN_BYTES);
        // A real design has both ink and paper, mostly paper.
        let white: u32 = bytes.iter().map(|b| b.count_ones()).sum();
        assert!(white > 60_000 && white < 120_000, "white pixels: {white}");
    }
}
