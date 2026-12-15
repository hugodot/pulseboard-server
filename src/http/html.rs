//! The little HTML the server writes itself: no templates, no front-end
//! framework. Everything that came from outside goes through [`escape`].

use axum::response::Html;

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

const STYLE: &str = "
:root { color-scheme: light dark; --ink: #111; --paper: #fff; --soft: #666; --line: #ccc; --warn: #b00020; }
@media (prefers-color-scheme: dark) { :root { --ink: #eee; --paper: #111; --soft: #aaa; --line: #444; --warn: #ff6b81; } }
* { box-sizing: border-box; }
body { margin: 0 auto; padding: 16px; max-width: 720px; font: 16px/1.45 system-ui, -apple-system, sans-serif;
       color: var(--ink); background: var(--paper); }
body.wide { max-width: 1200px; }
h1 { font-size: 1.5rem; margin: 0.4em 0; }
h2 { font-size: 1.1rem; margin: 1.8em 0 0.4em; padding-top: 0.8em; border-top: 2px solid var(--ink); }
p, li { margin: 0.4em 0; }
.soft { color: var(--soft); font-size: 0.9rem; }
.warn { color: var(--warn); font-weight: 600; }
.note { padding: 10px 12px; border: 2px solid var(--ink); margin: 12px 0; }
label { display: block; margin: 0.7em 0 0.2em; }
input[type=text], input[type=number], input[type=time], input[type=password] {
  width: 100%; max-width: 16em; padding: 8px; font: inherit; color: inherit; background: var(--paper);
  border: 1px solid var(--soft); border-radius: 4px; }
button { padding: 10px 16px; font: inherit; font-weight: 600; color: var(--paper); background: var(--ink);
         border: 0; border-radius: 4px; cursor: pointer; }
button.small { padding: 4px 10px; font-weight: 400; color: var(--ink); background: transparent; border: 1px solid var(--soft); }
ol.screens { list-style: none; padding: 0; }
ol.screens li { display: flex; align-items: center; gap: 8px; padding: 6px 0; border-bottom: 1px solid var(--line); }
ol.screens li span.grow { flex: 1; }
.check { display: flex; align-items: center; gap: 8px; margin: 0.3em 0; }
.check input { width: 1.2em; height: 1.2em; }
.previews img { width: 100%; max-width: 400px; height: auto; image-rendering: pixelated; border: 1px solid var(--line);
                display: block; margin: 4px 0 16px; background: #fff; }
table { border-collapse: collapse; width: 100%; font-size: 0.9rem; }
th, td { text-align: left; padding: 6px 8px; border-bottom: 1px solid var(--line); vertical-align: top; }
th { border-bottom: 2px solid var(--ink); }
.save { position: sticky; bottom: 0; padding: 12px 0; background: var(--paper); border-top: 1px solid var(--line); margin-top: 24px; }
";

// A whole page. `body` must already be escaped where it needs to be.
pub fn page(title: &str, wide: bool, body: &str) -> Html<String> {
    Html(format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <meta name=\"robots\" content=\"noindex\">\
         <title>{}</title><style>{STYLE}</style></head><body{}>\n{body}\n</body></html>\n",
        escape(title),
        if wide { " class=\"wide\"" } else { "" },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_defuses_markup() {
        assert_eq!(
            escape("<script>alert('x' & \"y\")</script>"),
            "&lt;script&gt;alert(&#39;x&#39; &amp; &quot;y&quot;)&lt;/script&gt;"
        );
        assert_eq!(escape("Tidebreak Outfitters"), "Tidebreak Outfitters");
    }
}
