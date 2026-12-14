//! One module per screen layout, plus the selector that decides which one a
//! given request should see.
//!
//! The designed screens also live here as PNGs (`01_sales_today.png`, ...).
//! Devices step through them in file-name order.

pub mod needs_help;
pub mod pairing;
pub mod sales;
pub mod selector;
pub mod support;

use std::fs::File;
use std::io::{self, BufReader};
use std::path::PathBuf;

use crate::render::pack::{HEIGHT, SCREEN_BYTES, WIDTH};

/// This folder. Baked in at build time, so it only works on the machine that
/// built the server.
const SCREENS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/render/screens");

/// The PNGs in this folder, sorted by file name.
fn image_paths() -> io::Result<Vec<PathBuf>> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(SCREENS_DIR)?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "png"))
        .collect();
    paths.sort();
    Ok(paths)
}

/// How many designed screens there are. 0 if the folder can't be read.
pub fn image_count() -> usize {
    image_paths().map_or(0, |paths| paths.len())
}

/// Load the PNG at `index` (by file name, wrapping past the last one) as the
/// 15,000 wire bytes.
///
/// The designs are saved as 400 × 300, 1-bit grayscale PNGs. That is already
/// the wire format (rows top to bottom, MSB first, 1 = white), so the decoded
/// pixels go out as they are.
pub fn image(index: usize) -> io::Result<Vec<u8>> {
    let paths = image_paths()?;
    if paths.is_empty() {
        return Err(io::Error::other("no .png in src/render/screens"));
    }
    let path = &paths[index % paths.len()];

    let mut reader = png::Decoder::new(BufReader::new(File::open(path)?)).read_info()?;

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
        let bytes = image(0).unwrap();
        assert_eq!(bytes.len(), SCREEN_BYTES);
        // A real design has both ink and paper, mostly paper.
        let white: u32 = bytes.iter().map(|b| b.count_ones()).sum();
        assert!(white > 60_000 && white < 120_000, "white pixels: {white}");
    }

    #[test]
    fn every_image_loads_and_the_index_wraps() {
        let count = image_count();
        assert!(count >= 2, "expected several designed screens, found {count}");
        for index in 0..count {
            assert_eq!(image(index).unwrap().len(), SCREEN_BYTES, "screen {index}");
        }
        assert_ne!(image(0).unwrap(), image(1).unwrap());
        assert_eq!(image(count).unwrap(), image(0).unwrap());
    }
}
