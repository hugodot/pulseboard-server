//! Compare each rendered screen with its designed PNG in `tests/designs`.
//!
//! Text is pixel-exact (the fonts are baked from the same rasteriser the
//! designs used). Charts are redrawn from numbers read off the designs, so a
//! few pixels along their lines differ. One constant bounds that.

use pulseboardserver::metrics::*;
use pulseboardserver::render::frame::Frame;
use pulseboardserver::render::pack::{HEIGHT, SCREEN_BYTES, WIDTH};
use pulseboardserver::render::{png, screens};

/// Most pixels a render may differ from its design by. 120,000 on the panel.
const MAX_DIFFERENT_PIXELS: usize = 400;

fn design(name: &str) -> [u8; SCREEN_BYTES] {
    let path = format!("{}/tests/designs/{name}.png", env!("CARGO_MANIFEST_DIR"));
    png::decode(&std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap()
}

fn bit(screen: &[u8; SCREEN_BYTES], x: usize, y: usize) -> bool {
    screen[y * (WIDTH / 8) + x / 8] & (0x80 >> (x % 8)) != 0
}

/// Differing pixels, and a coarse map of where they are for the failure text.
fn compare(ours: &[u8; SCREEN_BYTES], theirs: &[u8; SCREEN_BYTES]) -> (usize, String) {
    let mut count = 0;
    let mut cells = std::collections::BTreeMap::new();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            if bit(ours, x, y) != bit(theirs, x, y) {
                count += 1;
                *cells.entry((y / 20 * 20, x / 20 * 20)).or_insert(0usize) += 1;
            }
        }
    }
    let map = cells
        .iter()
        .map(|((y, x), n)| format!("  x {x}..{} y {y}..{}: {n}", x + 20, y + 20))
        .collect::<Vec<_>>()
        .join("\n");
    (count, map)
}

fn check(name: &str, canvas: pulseboardserver::render::canvas::Canvas) {
    let problems = canvas.layout_problems();
    assert!(problems.is_empty(), "{name}: {problems:?}");
    let ours = canvas.into_screen();
    if std::env::var_os("PULSEBOARD_SAVE_RENDERS").is_some() {
        let dir = format!("{}/target/renders", env!("CARGO_MANIFEST_DIR"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(format!("{dir}/{name}.png"), png::encode(&ours)).unwrap();
    }
    let (count, map) = compare(&ours, &design(name));
    assert!(
        count <= MAX_DIFFERENT_PIXELS,
        "{name}: {count} pixels differ from the design (limit {MAX_DIFFERENT_PIXELS})\n{map}"
    );
    println!("{name}: {count} pixels differ");
}

#[test]
fn sales_today_matches_its_design() {
    check(
        "01_sales_today",
        screens::sales_today::render(&SalesToday::example(), &Frame::example()),
    );
}
