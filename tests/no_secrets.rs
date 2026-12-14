//! Nothing that looks like a live key may sit in either repository.
//!
//! This reads every file git would commit (tracked, or new and not ignored)
//! in the server and, when it is alongside, the firmware, and looks for the
//! shapes real credentials have. Test data uses short made-up values
//! (`shpat-1`) that do not match.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Files git tracks or would add. `None` if this is not a git checkout.
fn committable_files(repo: &Path) -> Option<Vec<PathBuf>> {
    let mut files = Vec::new();
    for args in [
        &["ls-files"][..],
        &["ls-files", "--others", "--exclude-standard"][..],
    ] {
        let output = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(args)
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        files.extend(
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(|l| repo.join(l)),
        );
    }
    Some(files)
}

fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// Does `line` hold `prefix` followed by at least `min` more token characters?
fn has_token(line: &str, prefix: &str, min: usize) -> bool {
    line.match_indices(prefix).any(|(i, _)| {
        // Not in the middle of a longer word.
        let starts_word = line[..i]
            .chars()
            .next_back()
            .is_none_or(|c| !is_token_char(c));
        starts_word
            && line[i + prefix.len()..]
                .chars()
                .take_while(|c| is_token_char(*c))
                .count()
                >= min
    })
}

/// A name for what `line` looks like it holds, if anything.
fn looks_like_a_secret(line: &str) -> Option<&'static str> {
    const SHAPES: [(&str, usize, &str); 13] = [
        ("shpat_", 24, "a Shopify access token"),
        ("shpca_", 24, "a Shopify access token"),
        ("shppa_", 24, "a Shopify access token"),
        ("shprt_", 24, "a Shopify refresh token"),
        ("shpss_", 24, "a Shopify app secret"),
        ("EAA", 60, "a Meta access token"),
        ("ya29.", 30, "a Google access token"),
        ("1//0", 40, "a Google refresh token"),
        ("AIza", 35, "a Google API key"),
        ("GOCSPX-", 20, "a Google OAuth client secret"),
        ("sk_live_", 16, "a Stripe key"),
        ("ghp_", 36, "a GitHub token"),
        ("xoxb-", 20, "a Slack token"),
    ];
    for (prefix, min, what) in SHAPES {
        if has_token(line, prefix, min) {
            return Some(what);
        }
    }
    if line.contains("-----BEGIN") && line.contains("PRIVATE KEY") {
        return Some("a private key");
    }
    // A master key written out in full next to its name.
    if let Some(i) = line.find("PULSEBOARD_MASTER_KEY=") {
        let value = &line[i + "PULSEBOARD_MASTER_KEY=".len()..];
        let hex = value
            .trim_matches(['"', '\''])
            .chars()
            .take_while(|c| c.is_ascii_hexdigit())
            .count();
        if hex >= 64 {
            return Some("a master key");
        }
    }
    None
}

#[test]
fn the_shapes_are_recognised() {
    let fake = |prefix: &str, n: usize| format!("token = \"{prefix}{}\"", "a1B2".repeat(n / 4 + 1));
    assert!(looks_like_a_secret(&fake("shpat_", 32)).is_some());
    assert!(looks_like_a_secret(&fake("EAA", 120)).is_some());
    assert!(looks_like_a_secret(&fake("ya29.", 60)).is_some());
    assert!(looks_like_a_secret(&format!("PULSEBOARD_MASTER_KEY={}", "0f".repeat(32))).is_some());
    assert!(looks_like_a_secret("-----BEGIN RSA PRIVATE KEY-----").is_some());
    // Test values, placeholders and ordinary words are fine.
    assert!(looks_like_a_secret("X-Shopify-Access-Token: shpat-1").is_none());
    assert!(looks_like_a_secret("PULSEBOARD_MASTER_KEY=$(openssl rand -hex 32)").is_none());
    assert!(looks_like_a_secret("the SEAARCH for meaning").is_none());
    assert!(looks_like_a_secret("let leading = Deaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa;").is_none());
}

#[test]
fn no_file_holds_a_live_looking_key() {
    let server = Path::new(env!("CARGO_MANIFEST_DIR"));
    let firmware = server.join("../pulseboardfirmware");
    let mut found = Vec::new();
    let mut scanned = 0;
    for repo in [server.to_path_buf(), firmware] {
        let Some(files) = committable_files(&repo) else {
            continue;
        };
        for file in files {
            // Binary files (fonts, images, firmware) are skipped by being
            // unreadable as text.
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            scanned += 1;
            // This file names the shapes; it holds none.
            if file.ends_with("tests/no_secrets.rs") {
                continue;
            }
            for (number, line) in text.lines().enumerate() {
                if let Some(what) = looks_like_a_secret(line) {
                    found.push(format!(
                        "{}:{}: looks like {what}",
                        file.display(),
                        number + 1
                    ));
                }
            }
            let name = file
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            if name == "factory_records.csv" || name == ".env" || name.ends_with(".db") {
                found.push(format!(
                    "{}: this file must never be committed",
                    file.display()
                ));
            }
        }
    }
    assert!(
        scanned > 50,
        "expected to scan the repository, read only {scanned} files"
    );
    assert!(found.is_empty(), "possible secrets:\n{}", found.join("\n"));
}
