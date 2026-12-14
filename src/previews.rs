//! `render-previews`: every screen as a PNG, plus one contact sheet, to look
//! over before a box ships or after a design change.

use std::path::{Path, PathBuf};

use crate::data::example;
use crate::data::fixture::{example_shop, seed};
use crate::db::shops::{self, Shop};
use crate::db::store;
use crate::error::Result;
use crate::metrics::{AdReturn, ScreenData, ScreenKind, compute};
use crate::refresher;
use crate::render::canvas::Canvas;
use crate::render::frame::Frame;
use crate::render::pack::{HEIGHT, SCREEN_BYTES, WIDTH};
use crate::render::png;
use crate::render::screens::{self, status};
use crate::settings::Settings;
use crate::show;
use crate::state::AppState;

/// All twelve screens for the example store, straight from the example
/// warehouse and the example ad spend and sessions. Uses no database.
pub async fn example_screens(state: &AppState) -> Result<Vec<(String, Canvas)>> {
    let shop = example_shop();
    let settings = Settings::default();
    let built = state.warehouse.last_build_time(&shop).await?;
    let computed =
        compute::warehouse_screens(state.warehouse.as_ref(), &shop, &settings, built).await?;
    let f = &computed.frame;

    let mut spend = [None; 14];
    let rows = ["meta", "google_ads"]
        .into_iter()
        .flat_map(|n| example::spend(n, f.date(-14), f.date(-1)));
    for row in rows {
        let slot = &mut spend[((row.day - seed::today()).num_days() + 14) as usize];
        *slot = Some(slot.unwrap_or(0) + row.cents);
    }
    let mut all = computed.screens.clone();
    all.extend(
        AdReturn::compute(
            &shop,
            f,
            &computed.daily,
            &spend,
            settings.ad_return_target,
            computed.new_customers,
        )
        .map(ScreenData::AdReturn),
    );
    all.push(ScreenData::Conversion(example::conversion()));

    let frame = Frame {
        store: None,
        updated: f.updated_label(),
    };
    let mut out: Vec<(String, Canvas)> = all
        .iter()
        .map(|data| {
            (
                file_name(data.kind()),
                screens::render(data, &frame, &settings.thresholds),
            )
        })
        .collect();
    let named = Frame {
        store: Some(shop.name.clone()),
        updated: f.updated_label(),
    };
    out.push(("status_hello".into(), status::hello(&shop.name, &named)));
    out.push((
        "status_data_delayed".into(),
        status::data_delayed(&f.updated_long_label(), &named),
    ));
    out.push(("status_getting_ready".into(), status::getting_ready(&named)));
    out.push((
        "status_pairing".into(),
        status::pairing("K7Q-2MX", "AA:BB:CC:DD:EE:FF"),
    ));
    Ok(out)
}

/// A real shop's screens, as its device would get them right now.
pub async fn shop_screens(state: &AppState, shop: &Shop) -> Result<Vec<(String, Canvas)>> {
    refresher::refresh_shop(state, shop, true).await;
    let settings = shops::settings(&state.db, shop.id).await?;
    let now = state.clock.now();
    let mut out = vec![(
        "status_hello".to_string(),
        status::hello(&shop.name, &show::frame(state, shop, now)),
    )];
    for kind in show::available(state, shop, &settings).await? {
        if let Some(snapshot) = store::snapshot(&state.db, shop.id, kind).await? {
            let (_, canvas) = show::draw(state, shop, &settings, &snapshot, now);
            out.push((file_name(kind), canvas));
        }
    }
    Ok(out)
}

fn file_name(kind: ScreenKind) -> String {
    format!("{:02}_{}", kind.number(), kind.key())
}

/// Every screen on one sheet: three across, a thin gap between.
pub fn contact_sheet(screens: &[[u8; SCREEN_BYTES]]) -> (Vec<u8>, u32, u32) {
    const COLUMNS: usize = 3;
    const GAP: usize = 8;
    let rows = screens.len().div_ceil(COLUMNS).max(1);
    let width = COLUMNS * WIDTH + (COLUMNS + 1) * GAP;
    let height = rows * HEIGHT + (rows + 1) * GAP;
    let row_bytes = width / 8;
    // Start white. The gaps stay white; each screen gets a black outline.
    let mut bits = vec![0xFFu8; row_bytes * height];
    let mut set_black = |x: usize, y: usize| bits[y * row_bytes + x / 8] &= !(0x80 >> (x % 8));
    for (i, screen) in screens.iter().enumerate() {
        let (left, top) = (
            GAP + (i % COLUMNS) * (WIDTH + GAP),
            GAP + (i / COLUMNS) * (HEIGHT + GAP),
        );
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let white = screen[y * (WIDTH / 8) + x / 8] & (0x80 >> (x % 8)) != 0;
                if !white {
                    set_black(left + x, top + y);
                }
            }
        }
        for x in left - 1..=left + WIDTH {
            set_black(x, top - 1);
            set_black(x, top + HEIGHT);
        }
        for y in top - 1..=top + HEIGHT {
            set_black(left - 1, y);
            set_black(left + WIDTH, y);
        }
    }
    (bits, width as u32, height as u32)
}

/// Write the PNGs and the contact sheet into `dir`. Returns the files.
pub fn write(dir: &Path, screens: Vec<(String, Canvas)>) -> Result<Vec<PathBuf>> {
    std::fs::create_dir_all(dir)?;
    let mut files = Vec::new();
    let mut packed = Vec::new();
    for (name, canvas) in screens {
        let screen = canvas.into_screen();
        let path = dir.join(format!("{name}.png"));
        std::fs::write(&path, png::encode(&screen))?;
        files.push(path);
        packed.push(screen);
    }
    let (bits, width, height) = contact_sheet(&packed);
    let path = dir.join("contact_sheet.png");
    std::fs::write(&path, png::encode_bits(&bits, width, height))?;
    files.push(path);
    Ok(files)
}
