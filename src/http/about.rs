//! The page at `/about`: what a Pulseboard is, with a few example screens.
//! `/` sends a visitor here. Anyone can read it, so it says nothing about a
//! real shop or a real device, and it does not link to `/admin`.
//!
//! The page carries its own look (warm cream, dark brown, orange) and loads
//! nothing from another site. The pictures are the example screens, drawn
//! by the same code that draws for a device.

use axum::body::Body;
use axum::extract::Path;
use axum::http::header;
use axum::response::{Html, Response};

use super::html::escape;
use crate::error::{AppError, AppResult};
use crate::metrics::{ScreenData, ScreenKind, Thresholds};
use crate::render::frame::Frame;
use crate::render::png;
use crate::render::screens;

// The screen on the device pictured at the top.
pub const HERO: ScreenKind = ScreenKind::SalesToday;

// The screens pictured further down, each with its name and one line.
pub const SHOWN: [ScreenKind; 4] = [
    ScreenKind::LateOrders,
    ScreenKind::WhereIsIt,
    ScreenKind::Response,
    ScreenKind::BestSellers,
];

// Where a screen's picture is served.
pub fn picture_path(kind: ScreenKind) -> String {
    format!("/about/screens/{}.png", kind.key())
}

// One example screen as a PNG, such as `/about/screens/late_orders.png`.
// The numbers are the example store's, so the picture never changes
// between deploys and a browser may keep it for an hour.
pub async fn screen(Path(file): Path<String>) -> AppResult<Response> {
    let kind = file
        .strip_suffix(".png")
        .and_then(ScreenKind::from_key)
        .ok_or(AppError::NotFound)?;
    let canvas = screens::render(
        &ScreenData::example(kind),
        &Frame::example(),
        &Thresholds::default(),
    );
    Response::builder()
        .header(header::CONTENT_TYPE, "image/png")
        .header(header::CACHE_CONTROL, "public, max-age=3600")
        .body(Body::from(png::encode(&canvas.into_screen())))
        .map_err(|e| AppError::Internal(e.to_string()))
}

pub async fn page() -> Html<String> {
    Html(document())
}

// The three steps under "How it works": a title and a sentence or two.
// `&#8209;` is a hyphen a line cannot break at, for Wi-Fi and USB-C.
const STEPS: [(&str, &str); 3] = [
    (
        "Switch it on",
        "It arrives set up for your store. Press the power button on the side.",
    ),
    (
        "Join your Wi&#8209;Fi",
        "On your phone, pick your shop's Wi&#8209;Fi and type its password. There is no app to install and no account to make.",
    ),
    (
        "Leave it on your desk",
        "Your store's numbers appear within a minute. From then on it moves to the next screen about every ten minutes.",
    ),
];

// The cards under "Made to be left alone": a title, a sentence or two, and
// the inside of a 24 by 24 line drawing.
const FACTS: [(&str, &str, &str); 6] = [
    (
        "Easy to read",
        "A black-and-white e-paper screen, 4.2 inches across. It does not glow, and you can read it from across the room.",
        r#"<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M7 10h6M7 14h10"/>"#,
    ),
    (
        "Changes by itself",
        "It moves to the next screen about every ten minutes. The two side buttons go forward and back.",
        r#"<path d="M5 9h13l-3-3M19 15H6l3 3"/>"#,
    ),
    (
        "Fresh through the day",
        "It fetches new numbers about every fifty minutes. The corner of each screen says when they were last worked out.",
        r#"<circle cx="12" cy="12" r="8"/><path d="M12 8v4l3 2"/>"#,
    ),
    (
        "Rests overnight",
        "It stops updating at night to save its battery and starts again in the morning. You choose the hours.",
        r#"<path d="M19 14.5A7.5 7.5 0 0 1 9.5 5a7.5 7.5 0 1 0 9.5 9.5z"/>"#,
    ),
    (
        "No cable on the desk",
        "It runs on its battery and charges by USB&#8209;C. It says so when it needs a charge, and it works while charging.",
        r#"<rect x="3" y="8" width="16" height="8" rx="2"/><path d="M21.5 11v2M6.5 11v2M9.5 11v2"/>"#,
    ),
    (
        "Yours to arrange",
        "It holds five screens at a time. You choose which, and their order, from a private link we send you.",
        r#"<path d="M4 7h10M18 7h2M4 17h2M10 17h10"/><circle cx="16" cy="7" r="2"/><circle cx="8" cy="17" r="2"/>"#,
    ),
];

// A screen's picture inside a drawn device. `extra` adds a class.
fn device(kind: ScreenKind, extra: &str) -> String {
    format!(
        "<figure class=\"device{extra}\"><div class=\"glass\">\
         <img src=\"{}\" width=\"400\" height=\"300\" alt=\"The {} screen, with example numbers.\">\
         </div></figure>",
        picture_path(kind),
        escape(kind.title()),
    )
}

fn document() -> String {
    let steps: String = STEPS
        .iter()
        .enumerate()
        .map(|(i, (title, text))| {
            format!(
                "<li class=\"step step--{n}\"><p class=\"eyebrow\">Step {n:02}</p><h3>{title}</h3><p>{text}</p></li>\n",
                n = i + 1,
            )
        })
        .collect();
    let cards: String = SHOWN
        .iter()
        .map(|&kind| {
            format!(
                "<article class=\"card\"><div class=\"photo\">{}</div>\
                 <div class=\"info\"><h3>{}</h3><p>{}</p></div></article>\n",
                device(kind, ""),
                escape(kind.title()),
                escape(kind.summary()),
            )
        })
        .collect();
    let pills: String = ScreenKind::ALL
        .iter()
        .map(|kind| format!("<li>{}</li>", escape(kind.title())))
        .collect();
    let facts: String = FACTS
        .iter()
        .map(|(title, text, drawing)| {
            format!(
                "<div class=\"fact\"><div class=\"fact-head\"><span class=\"dot\">\
                 <svg viewBox=\"0 0 24 24\" aria-hidden=\"true\">{drawing}</svg></span><h3>{title}</h3></div>\
                 <p>{text}</p></div>\n"
            )
        })
        .collect();
    let hero = device(HERO, " device--hero");

    format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex">
<meta name="description" content="Pulseboard is a small e-paper display that shows an online store's numbers.">
<title>Pulseboard</title><style>{STYLE}</style></head>
<body>
<header class="bar"><div class="wrap"><a class="mark" href="/about">Pulseboard</a></div></header>
<main>
<section class="hero"><div class="wrap hero-grid">
<div class="hero-copy">
<ul class="points"><li>E-paper screen</li><li>No app</li><li>No account</li></ul>
<h1>Your store's numbers, on your desk.</h1>
<p class="lead">Pulseboard is a small e-paper display for an online store. It sits on a desk and shows today's sales, late orders and how fast customers are getting a reply. It keeps itself up to date.</p>
</div>
{hero}
</div></section>

<section class="steps"><div class="wrap">
<h2>How it works</h2>
<ol class="step-grid">
{steps}</ol>
</div></section>

<section class="screens"><div class="wrap">
<h2>What it shows</h2>
<p class="sub">Each screen answers one question about the store. These four are drawn from example numbers.</p>
<div class="card-grid">
{cards}</div>
<div class="all"><p class="eyebrow">All the screens</p><ul class="pills">{pills}</ul></div>
</div></section>

<section class="facts"><div class="wrap">
<h2>Made to be left alone</h2>
<p class="sub">Once it is on your Wi&#8209;Fi it looks after itself, apart from a charge now and then.</p>
<div class="fact-grid">
{facts}</div>
</div></section>
</main>
<footer class="foot"><div class="wrap"><span class="mark">Pulseboard</span><p>The screens on this page show example numbers, not a real store's.</p></div></footer>
</body></html>
"#
    )
}

const STYLE: &str = r#"
:root { color-scheme: light; --cream: #F9F7EF; --bone: #E9E5D6; --line: #D3C5BF; --ink: #1B1513; --text: #55524E;
        --mocha: #4E403B; --taupe: #75665F; --orange: #FF4A00; }
*, *::before, *::after { box-sizing: border-box; }
html { -webkit-text-size-adjust: 100%; }
body { margin: 0; color: var(--text); background: var(--cream);
       font: 400 18px/26px "Helvetica Neue", Helvetica, Arial, sans-serif;
       -webkit-font-smoothing: antialiased; -moz-osx-font-smoothing: grayscale; }
h1, h2, h3, p, ul, ol, figure { margin: 0; padding: 0; }
h1, h2, h3 { color: var(--ink); font-weight: 500; text-wrap: balance; }
h1 { font-size: 40px; line-height: 40px; letter-spacing: -0.5px; }
h2 { font-size: 32px; line-height: 34px; text-align: center; }
h3 { font-size: 24px; line-height: 28px; }
section { padding: 56px 0; }
.wrap { width: min(100% - 48px, 1320px); margin: 0 auto; }
.sub { max-width: 640px; margin: 16px auto 0; font-size: 20px; line-height: 28px; text-align: center; text-wrap: balance; }
.eyebrow { color: var(--accent, var(--taupe)); font-size: 11px; line-height: 14px; font-weight: 500; letter-spacing: 3px;
           text-transform: uppercase; }

.bar { color: #fff; background: var(--mocha); }
.bar .wrap { display: flex; align-items: center; min-height: 64px; }
.mark { display: inline-flex; align-items: center; gap: 10px; color: #fff; font-size: 22px; line-height: 1; font-weight: 500;
        letter-spacing: -0.2px; text-decoration: none; }
.mark::before { content: ""; width: 12px; height: 12px; border-radius: 3px; background: var(--orange); }
a.mark:focus-visible { outline: 2px solid var(--orange); outline-offset: 4px; }

.hero-grid { display: grid; gap: 48px; align-items: center; }
.hero-copy { display: flex; flex-direction: column; gap: 32px; }
.points { display: flex; flex-wrap: wrap; gap: 12px; list-style: none; color: var(--taupe); font-size: 14px; line-height: 18px;
          font-weight: 500; }
.points li { display: inline-flex; align-items: center; }
.points li:not(:last-child)::after { content: ""; width: 1px; height: 14px; margin-left: 12px; background: var(--orange); }
.lead { font-size: 20px; line-height: 28px; }

.device { width: fit-content; max-width: 100%; margin: 0 auto; padding: 12px; background: #fff; border: 1px solid var(--line);
          border-radius: 16px; box-shadow: 0 24px 48px -24px rgba(27, 21, 19, 0.35); }
.device--hero { padding: 18px; border-radius: 22px; }
.glass { isolation: isolate; overflow: hidden; border-radius: 3px; background: #EEECE4;
         box-shadow: 0 0 0 1px rgba(27, 21, 19, 0.18); }
.glass img { display: block; width: 400px; max-width: 100%; height: auto; mix-blend-mode: multiply; }
/* A screen is 400 pixels wide. Shown at that size or on a sharp display, keep its pixels square. A narrow
   window on an ordinary display shrinks it, and there the browser's smoothing reads better. */
@media (min-width: 520px), (min-resolution: 2dppx) { .glass img { image-rendering: pixelated; } }

.step-grid { display: grid; gap: 20px; max-width: 640px; margin: 40px auto 0; list-style: none; }
.step { --accent: #587322; display: flex; flex-direction: column; gap: 18px; padding: 32px; border-radius: 8px;
        background: var(--bone); }
.step--2 { --accent: #B23651; }
.step--3 { --accent: #2D4870; }
.step p:last-child, .info p, .fact p { font-size: 16px; line-height: 22px; }

.screens { background: #fff; }
.card-grid { display: grid; grid-template-columns: minmax(0, 484px); justify-content: center; gap: 24px; margin-top: 48px; }
.card { overflow: hidden; background: var(--cream); border: 1px solid var(--line); border-radius: 10px; }
.photo { padding: 16px; background: var(--bone); }
.info { display: flex; flex-direction: column; gap: 8px; padding: 24px 28px 28px; }
.all { margin-top: 48px; text-align: center; }
.pills { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; max-width: 760px; margin: 16px auto 0;
         list-style: none; }
.pills li { padding: 6px 14px; color: var(--mocha); background: var(--cream); border: 1px solid var(--line);
            border-radius: 72px; font-size: 14px; line-height: 18px; font-weight: 500; }

.facts { background: var(--mocha); }
.facts h2 { color: #fff; }
.facts .sub { color: var(--cream); }
.fact-grid { display: grid; gap: 20px; margin-top: 48px; }
.fact { display: flex; flex-direction: column; gap: 12px; padding: 24px; background: var(--cream);
        border: 1px solid var(--line); border-radius: 8px; }
.fact-head { display: flex; align-items: center; gap: 14px; }
.fact h3 { font-size: 20px; line-height: 24px; }
.dot { display: inline-flex; flex: 0 0 38px; align-items: center; justify-content: center; width: 38px; height: 38px;
       border-radius: 50%; background: #CEE0A8; }
.fact:nth-child(2) .dot { background: #FFC9B2; }
.fact:nth-child(3) .dot { background: #B8CAE5; }
.fact:nth-child(4) .dot { background: #FFD666; }
.fact:nth-child(5) .dot { background: #F29DB0; }
.dot svg { width: 20px; height: 20px; fill: none; stroke: var(--ink); stroke-width: 1.6; stroke-linecap: round;
           stroke-linejoin: round; }

.foot { padding: 40px 0; color: var(--line); background: var(--ink); font-size: 14px; line-height: 20px; }
.foot .wrap { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 12px 32px; }

@media (min-width: 640px) {
  .photo { padding: 28px; }
  .fact-grid { grid-template-columns: repeat(2, 1fr); }
}
@media (min-width: 1040px) {
  h1 { font-size: 56px; line-height: 54px; }
  h2 { font-size: 40px; line-height: 42px; }
  section { padding: 80px 0; }
  .wrap { width: min(100% - 120px, 1320px); }
  .hero-grid { grid-template-columns: minmax(0, 500px) auto; justify-content: space-between; }
  .device--hero { margin: 0; }
  .step-grid { grid-template-columns: repeat(3, 1fr); max-width: none; }
  .card-grid { grid-template-columns: repeat(2, 484px); }
  .fact-grid { grid-template-columns: repeat(3, 1fr); }
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_pictures_the_chosen_screens_and_names_every_screen() {
        let page = document();
        for kind in SHOWN.into_iter().chain([HERO]) {
            assert!(
                page.contains(&format!("src=\"{}\"", picture_path(kind))),
                "{kind:?}"
            );
        }
        assert_eq!(page.matches("<img ").count(), SHOWN.len() + 1);
        for kind in ScreenKind::ALL {
            assert!(
                page.contains(&format!("<li>{}</li>", escape(kind.title()))),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn the_page_is_safe_to_show_anyone() {
        let page = document();
        // No way in to our pages, and nothing fetched from another site.
        assert!(!page.contains("/admin") && !page.contains("/s/"));
        assert!(!page.contains("http://") && !page.contains("https://"));
        // It stays out of search engines, like the server's other pages.
        assert!(page.contains("<meta name=\"robots\" content=\"noindex\">"));
    }
}
