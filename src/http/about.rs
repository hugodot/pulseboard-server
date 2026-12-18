//! The page at `/about`: what a Pulseboard is, with a few example screens.
//! `/` sends a visitor here. Anyone can read it, so it says nothing about a
//! real shop or a real device, and it does not link to `/admin`.
//!
//! The page carries its own look (warm cream, dark brown, orange) and loads
//! nothing from another site. The pictures are the example screens, drawn
//! by the same code that draws for a device, each inside a drawing of the
//! device itself. The ring beside the Pulseboard name is the Influx logo.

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
const FACTS: [(&str, &str, &str); 5] = [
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
];

// A screen's picture inside a drawing of the device: the screen, then the
// speaker, the light, the microphone and the OK button under it, and the
// two side buttons. `extra` adds a class.
fn device(kind: ScreenKind, extra: &str) -> String {
    format!(
        "<figure class=\"device{extra}\"><div class=\"body\"><div class=\"glass\">\
         <img src=\"{}\" width=\"400\" height=\"300\" alt=\"The {} screen, with example numbers.\"></div>\
         <span class=\"grille\"></span><span class=\"led\"></span><span class=\"mic\"></span><span class=\"ok\"></span>\
         <span class=\"side side--up\"></span><span class=\"side side--down\"></span></div></figure>",
        picture_path(kind),
        escape(kind.title()),
    )
}

// The orange ring of the Influx logo, without its lettering: the outline
// from influx.com's own logo file, 30.76 units across.
const INFLUX_RING: &str = "M20.3646 22.9248C18.9294 23.8557 17.2227 24.4376 15.3608 24.4376C13.4988 24.4376 11.7921 23.8945 10.3569 22.9248L5.85726 27.4632C8.45617 29.519 11.7921 30.7603 15.3608 30.7603C18.9294 30.7603 22.2653 29.519 24.8643 27.4632L20.3646 22.9248ZM6.32273 15.3995C6.32273 13.5376 6.86579 11.8309 7.83554 10.3957L3.29713 5.85726C1.24127 8.49496 0 11.7921 0 15.3995C0 19.007 1.24127 22.3041 3.29713 24.903L7.83554 20.3646C6.86579 18.9294 6.32273 17.2227 6.32273 15.3995ZM15.3995 0C11.7921 0 8.49496 1.24127 5.89605 3.29713L10.4345 7.83554C11.8697 6.90458 13.5764 6.32273 15.4383 6.32273C17.3002 6.32273 19.007 6.86579 20.4422 7.83554L24.903 3.29713C22.3041 1.24127 18.9682 0 15.3995 0ZM27.4632 5.85726L22.9248 10.3957C23.8557 11.8309 24.4376 13.5376 24.4376 15.3995C24.4376 17.2227 23.8945 18.9682 22.9248 20.4034L27.4632 24.9418C29.519 22.3429 30.7603 19.007 30.7603 15.4383C30.7603 11.8697 29.519 8.49496 27.4632 5.85726Z";

// The ring, to stand beside the Pulseboard name.
fn logo() -> String {
    format!("<svg class=\"logo\" viewBox=\"0 0 30.7603 30.7603\" role=\"img\" aria-label=\"Influx\"><path d=\"{INFLUX_RING}\"/></svg>")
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
    let logo = logo();

    format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex">
<meta name="description" content="Pulseboard is a passive e-paper display that shows an online store's numbers.">
<title>Pulseboard</title><style>{STYLE}</style></head>
<body>
<header class="bar"><div class="wrap"><a class="mark" href="/about">{logo}Pulseboard</a></div></header>
<main>
<section class="hero"><div class="wrap hero-grid">
<div class="hero-copy">
<ul class="points"><li>E-paper screen</li><li>No app</li><li>No account</li></ul>
<h1>Your store's numbers, on your desk.</h1>
<p class="lead">Pulseboard is a passive e-paper display for online stores. It sits on a desk and shows today's sales, late orders and how fast customers are getting a reply, and automatically updates this data.</p>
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
<footer class="foot"><div class="wrap"><span class="mark">{logo}Pulseboard</span><p>The screens on this page show example numbers, not a real store's.</p></div></footer>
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
.logo { flex: none; width: 24px; height: 24px; fill: var(--orange); }
a.mark:focus-visible { outline: 2px solid var(--orange); outline-offset: 4px; }

.hero-grid { display: grid; gap: 48px; align-items: center; }
.hero-copy { display: flex; flex-direction: column; gap: 32px; }
.points { display: flex; flex-wrap: wrap; gap: 12px; list-style: none; color: var(--taupe); font-size: 14px; line-height: 18px;
          font-weight: 500; }
.points li { display: inline-flex; align-items: center; }
.points li:not(:last-child)::after { content: ""; width: 1px; height: 14px; margin-left: 12px; background: var(--orange); }
.lead { font-size: 20px; line-height: 28px; }

/* The device, drawn to the real one's proportions: a square white body, the screen at the top, and under it the
   speaker, the light, the microphone and the round OK button. The two side buttons are on the right edge. At
   full size the body is 452 pixels square and the screen exactly 400 by 300. Every part is placed as a share of
   the body, so a narrow window shrinks the whole device together. */
.device { width: min(100%, 452px); margin: 0 auto; }
.body { position: relative; aspect-ratio: 1; border-radius: 4.6%; background: linear-gradient(#fff, #F3F2EE);
        box-shadow: 0 0 0 1px #DBD8D1, inset 0 0 0 2px #fff, 0 28px 48px -24px rgba(27, 21, 19, 0.4); }
.body span { position: absolute; }
.glass { position: absolute; left: calc(100% * 26 / 452); top: calc(100% * 24 / 452); width: calc(100% * 400 / 452);
         aspect-ratio: 4 / 3; isolation: isolate; overflow: hidden; border-radius: 3.5% / 4.667%; background: #E9E9E5;
         box-shadow: 0 0 0 1px #CFCCC5, 0 0 0 3px #F0EFEB; }
.glass img { display: block; width: 100%; height: 100%; mix-blend-mode: multiply; }
.glass::after { content: ""; position: absolute; inset: 0; border-radius: inherit; pointer-events: none;
                box-shadow: inset 0 1px 3px rgba(27, 21, 19, 0.3); }
.grille { left: 8.8%; top: 85.8%; width: 17.94%; height: 7.16%;
          background: radial-gradient(circle closest-side, #2B2623 0 30%, transparent 37%) 0 0 / calc(100% / 6) calc(100% / 3); }
.led, .mic, .ok { aspect-ratio: 1; border-radius: 50%; }
.led { left: 27.85%; top: 89.15%; width: 0.8%; background: #C9C6BF; }
.mic { left: 78.03%; top: 89.1%; width: 0.9%; background: #2B2623; }
.ok { right: 5.4%; bottom: 5.85%; width: 9.2%; background: linear-gradient(#fff, #F1F0EC);
      box-shadow: inset 0 0 0 1px #CFCCC5, 0 0 0 3px #F6F5F2, 0 0 0 4px #D3D0C9; }
.side { left: 100%; width: 0.8%; border-radius: 0 3px 3px 0; background: #EFEDE8; box-shadow: 0 0 0 1px #DBD8D1; }
.side--up { top: 61.2%; height: 12.7%; }
.side--down { top: 76.9%; height: 11.9%; }
/* A screen is 400 pixels wide. Shown at that size or on a sharp display, keep its pixels square. A narrow
   window on an ordinary display shrinks it, and there the browser's smoothing reads better. */
@media (min-width: 540px), (min-resolution: 2dppx) { .glass img { image-rendering: pixelated; } }

.step-grid { display: grid; gap: 20px; max-width: 640px; margin: 40px auto 0; list-style: none; }
.step { --accent: #587322; display: flex; flex-direction: column; gap: 18px; padding: 32px; border-radius: 8px;
        background: var(--bone); }
.step--2 { --accent: #B23651; }
.step--3 { --accent: #2D4870; }
.step p:last-child, .info p, .fact p { font-size: 16px; line-height: 22px; }

.screens { background: #fff; }
.card-grid { display: grid; grid-template-columns: minmax(0, 494px); justify-content: center; gap: 24px; margin-top: 48px; }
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

/* Five cards: in rows of two or three, with the last row centred. */
@media (min-width: 640px) {
  .photo { padding: 20px; }
  .fact-grid { grid-template-columns: repeat(4, 1fr); }
  .fact { grid-column: span 2; }
  .fact:nth-child(5) { grid-column: 2 / span 2; }
}
@media (min-width: 1040px) {
  h1 { font-size: 56px; line-height: 54px; }
  h2 { font-size: 40px; line-height: 42px; }
  section { padding: 80px 0; }
  .wrap { width: min(100% - 120px, 1320px); }
  .hero-grid { grid-template-columns: minmax(0, 500px) 452px; justify-content: space-between; }
  .device--hero { margin: 0; }
  .step-grid { grid-template-columns: repeat(3, 1fr); max-width: none; }
  .fact-grid { grid-template-columns: repeat(6, 1fr); }
  .fact:nth-child(4) { grid-column: 2 / span 2; }
  .fact:nth-child(5) { grid-column: span 2; }
}
@media (min-width: 1140px) {
  .card-grid { grid-template-columns: repeat(2, 494px); }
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
