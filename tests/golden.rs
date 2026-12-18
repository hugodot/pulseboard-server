//! Compare the rendered screens with the designed PNGs in `tests/designs`,
//! and with the approved renders in `tests/golden`.
//!
//! Text is pixel-exact: the fonts are baked from the rasteriser the designs
//! used. Chart lines are redrawn from numbers read off the designs, so a few
//! pixels along them differ. One constant bounds that.
//!
//! Some designs are older than the screen they stand for (the content was
//! changed to fit the data that exists). Those parts are listed per screen
//! and left out of the comparison; everything else must still match.
//!
//! The header is left out for every design. The designs were drawn with a
//! white header and a rule under it; since 16 Dec 2026 every screen has a
//! black band there instead (Hugo: "the black header makes it easier to
//! read from afar"). The designs were not redrawn, so the top 72 rows are
//! skipped and the rest of each screen is still checked pixel for pixel.
//!
//! So is the bottom left corner. The designs have a boxed EXAMPLE DATA label
//! there. Since 19 Dec 2026 no screen is labelled as example data (Hugo:
//! "remove the 'example data' label from the screens"): the corner holds the
//! shop's name, or nothing. The designs were not redrawn for this either.
//!
//! To approve new renders after a deliberate change:
//!
//!     PULSEBOARD_UPDATE_GOLDEN=1 cargo test --test golden

use pulseboardserver::metrics::{ScreenData, ScreenKind, Thresholds};
use pulseboardserver::render::canvas::Canvas;
use pulseboardserver::render::frame::{Frame, HEADER_HEIGHT};
use pulseboardserver::render::pack::{HEIGHT, SCREEN_BYTES, WIDTH};
use pulseboardserver::render::{png, screens};

// Most pixels a render may differ from its design by, outside the parts
// that changed on purpose. There are 120,000 pixels on the panel.
const MAX_DIFFERENT_PIXELS: usize = 400;

// `(x, y, width, height)` of a part of a design that no longer applies.
type Changed = (usize, usize, usize, usize);

// The header band: the top rows of every screen, right across. The designs
// have the old white header there, so it is never compared with them.
const HEADER: Changed = (0, 0, WIDTH, HEADER_HEIGHT as usize);

// Where the designs have their boxed EXAMPLE DATA label, in the footer. No
// screen draws it any more, so it is never compared with them.
const EXAMPLE_LABEL: Changed = (14, 277, 96, 18);

struct Design {
    file: &'static str,
    kind: ScreenKind,
    changed: &'static [Changed],
}

const DESIGNS: &[Design] = &[
    Design {
        file: "01_sales_today",
        kind: ScreenKind::SalesToday,
        changed: &[],
    },
    Design {
        file: "02_late_orders",
        kind: ScreenKind::LateOrders,
        // The design gave reasons for lateness, which the warehouse does not
        // have. The rows now show how long the orders have waited, and the
        // subtitle states the rule. The oldest order is 6 days old, not 4,
        // so that it agrees with the "over 5 days" row.
        changed: &[
            (14, 40, 228, 20),
            (14, 80, 223, 39),
            (14, 134, 223, 20),
            (14, 170, 223, 20),
            (262, 210, 113, 32),
        ],
    },
    Design {
        file: "03_where_is_it",
        kind: ScreenKind::WhereIsIt,
        // "Stuck parcels" needs carrier tracking. It is now "Unanswered".
        changed: &[(282, 80, 105, 58)],
    },
    Design {
        file: "04_response",
        kind: ScreenKind::Response,
        changed: &[],
    },
    Design {
        file: "05_returns",
        kind: ScreenKind::Refunds,
        // Return reasons are not in the warehouse. The screen is now about
        // refunds: new title, the most refunded items, and two new labels.
        changed: &[
            (14, 8, 260, 52),
            (14, 80, 243, 179),
            (282, 80, 105, 14),
            (282, 140, 105, 14),
        ],
    },
    Design {
        file: "07_best_sellers",
        kind: ScreenKind::BestSellers,
        // "size M sold out" needs stock levels. It is now last week's units.
        changed: &[(262, 239, 113, 16)],
    },
    Design {
        file: "08_customers",
        kind: ScreenKind::Customers,
        // The bars follow the example store's orders per day, which were
        // reworked so that every screen's numbers agree with each other.
        changed: &[(14, 96, 243, 135)],
    },
];

fn load(dir: &str, name: &str) -> Option<[u8; SCREEN_BYTES]> {
    let path = format!("{}/tests/{dir}/{name}.png", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).ok()?;
    Some(png::decode(&bytes).unwrap_or_else(|e| panic!("{path}: {e}")))
}

fn bit(screen: &[u8; SCREEN_BYTES], x: usize, y: usize) -> bool {
    screen[y * (WIDTH / 8) + x / 8] & (0x80 >> (x % 8)) != 0
}

// Differing pixels outside `changed`, and a coarse map of where they are.
fn compare(ours: &[u8; SCREEN_BYTES], theirs: &[u8; SCREEN_BYTES], changed: &[Changed]) -> (usize, String) {
    let mut count = 0;
    let mut cells = std::collections::BTreeMap::new();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let skipped = changed
                .iter()
                .any(|&(cx, cy, w, h)| x >= cx && x < cx + w && y >= cy && y < cy + h);
            if !skipped && bit(ours, x, y) != bit(theirs, x, y) {
                count += 1;
                *cells.entry((y / 10 * 10, x / 20 * 20)).or_insert(0usize) += 1;
            }
        }
    }
    let map = cells
        .iter()
        .map(|((y, x), n)| format!("  x {x}..{} y {y}..{}: {n}", x + 20, y + 10))
        .collect::<Vec<_>>()
        .join("\n");
    (count, map)
}

fn save(dir: &str, name: &str, screen: &[u8; SCREEN_BYTES]) {
    let dir = format!("{}/{dir}", env!("CARGO_MANIFEST_DIR"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png::encode(screen)).unwrap();
}

fn file_name(kind: ScreenKind) -> String {
    format!("{:02}_{}", kind.number(), kind.key())
}

#[test]
fn renders_match_their_designs() {
    let mut failures = Vec::new();
    for design in DESIGNS {
        // No screen warns here: the designs show every screen at rest.
        let canvas = screens::render(
            &ScreenData::example(design.kind),
            &Frame::example(),
            &Thresholds::none(),
        );
        let ours = canvas.into_screen();
        let theirs = load("designs", design.file).expect("design PNG");
        // Everything below the header, less the old label in the footer and
        // the parts that changed on purpose.
        let mut left_out = vec![HEADER, EXAMPLE_LABEL];
        left_out.extend_from_slice(design.changed);
        let (count, map) = compare(&ours, &theirs, &left_out);
        println!("{}: {count} pixels differ", design.file);
        if std::env::var_os("PULSEBOARD_SHOW_DIFFS").is_some() && count > 0 {
            println!("{map}");
        }
        if count > MAX_DIFFERENT_PIXELS {
            failures.push(format!(
                "{}: {count} pixels differ from the design (limit {MAX_DIFFERENT_PIXELS})\n{map}",
                design.file
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// Every screen and status screen, as approved. Exact.
fn all_renders() -> Vec<(String, Canvas)> {
    let frame = Frame::example();
    let store = Frame {
        store: Some("Tidebreak Outfitters".into()),
        updated: "14:30".into(),
    };
    let mut out: Vec<(String, Canvas)> = ScreenKind::ALL
        .into_iter()
        .map(|kind| {
            (
                file_name(kind),
                screens::render(&ScreenData::example(kind), &frame, &Thresholds::default()),
            )
        })
        .collect();
    out.push((
        "status_hello".into(),
        screens::status::hello("Tidebreak Outfitters", &store),
    ));
    out.push((
        "status_data_delayed".into(),
        screens::status::data_delayed("Tuesday 11:05", &store),
    ));
    out.push((
        "status_getting_ready".into(),
        screens::status::getting_ready(&store),
    ));
    out
}

// How much of a part of a screen is black, from 0 to 1.
fn black_share(screen: &[u8; SCREEN_BYTES], (x0, y0, w, h): Changed) -> f64 {
    let mut black = 0;
    for y in y0..y0 + h {
        for x in x0..x0 + w {
            if !bit(screen, x, y) {
                black += 1;
            }
        }
    }
    black as f64 / (w * h) as f64
}

#[test]
fn every_screen_has_the_black_header() {
    let band = HEADER_HEIGHT as usize;
    for (name, canvas) in all_renders() {
        let screen = canvas.into_screen();
        // The band runs edge to edge: both margins are black all the way
        // down it, where no word or number can be.
        assert_eq!(
            black_share(&screen, (0, 0, 14, band)),
            1.0,
            "{name}: left edge of the header"
        );
        assert_eq!(
            black_share(&screen, (WIDTH - 12, 0, 12, band)),
            1.0,
            "{name}: right edge of the header"
        );
        // Its top rows are black right across. So are its bottom rows, except
        // on Hello, whose band is taller to hold two lines of title: the
        // shop's name crosses these rows there.
        assert_eq!(
            black_share(&screen, (0, 0, WIDTH, 5)),
            1.0,
            "{name}: top of the header"
        );
        if name != "status_hello" {
            assert_eq!(
                black_share(&screen, (0, band - 3, WIDTH, 3)),
                1.0,
                "{name}: bottom of the header"
            );
        }
        // It is black with white words on it, not the other way round.
        let share = black_share(&screen, HEADER);
        assert!(
            share > 0.6,
            "{name}: only {:.0}% of the header is black",
            share * 100.0
        );
        // Under a data screen's band there is a clear white gap, so a dark
        // panel below never merges with it. (Hello's band is taller.)
        if !name.starts_with("status_") {
            assert_eq!(
                black_share(&screen, (0, band, WIDTH, 8)),
                0.0,
                "{name}: gap under the header"
            );
        }
    }
}

#[test]
fn no_screen_is_labelled_as_example_data() {
    // The footer's left end: from the edge to where UPDATED can begin.
    let corner: Changed = (0, 271, 200, HEIGHT - 271);
    for kind in ScreenKind::ALL {
        let data = ScreenData::example(kind);
        // With no shop to name, the corner is empty: no label, no box.
        let unnamed = screens::render(&data, &Frame::example(), &Thresholds::default()).into_screen();
        assert_eq!(
            black_share(&unnamed, corner),
            0.0,
            "{kind:?}: something is drawn at the bottom left"
        );
        // The design did have the label there, so the check above can fail.
        if let Some(design) = DESIGNS.iter().find(|d| d.kind == kind) {
            let theirs = load("designs", design.file).expect("design PNG");
            assert!(
                black_share(&theirs, EXAMPLE_LABEL) > 0.2,
                "{kind:?}: the design's label is not where this test looks"
            );
        }
        // With a shop, its name is there and nothing else: the same picture
        // as the unnamed one everywhere outside that corner.
        let frame = Frame {
            store: Some("Tidebreak Outfitters".into()),
            ..Frame::example()
        };
        let named = screens::render(&data, &frame, &Thresholds::default()).into_screen();
        assert!(
            black_share(&named, corner) > 0.0,
            "{kind:?}: the shop's name is missing"
        );
        let (different, _) = compare(&named, &unnamed, &[corner]);
        assert_eq!(
            different, 0,
            "{kind:?}: naming the shop changed more than the corner"
        );
    }
}

#[test]
fn renders_match_the_approved_ones() {
    let update = std::env::var_os("PULSEBOARD_UPDATE_GOLDEN").is_some();
    let mut failures = Vec::new();
    for (name, canvas) in all_renders() {
        let problems = canvas.layout_problems();
        assert!(problems.is_empty(), "{name}: {problems:?}");
        let ours = canvas.into_screen();
        if update {
            save("tests/golden", &name, &ours);
            continue;
        }
        match load("golden", &name) {
            None => failures.push(format!("{name}: no approved render in tests/golden")),
            Some(approved) => {
                let (count, map) = compare(&ours, &approved, &[]);
                if count > 0 {
                    save("target/renders", &name, &ours);
                    failures.push(format!(
                        "{name}: {count} pixels differ from the approved render\n{map}"
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{}\nThe new renders are in target/renders. If the change is intended, run\n  PULSEBOARD_UPDATE_GOLDEN=1 cargo test --test golden",
        failures.join("\n")
    );
}
