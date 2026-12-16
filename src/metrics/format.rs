//! How numbers are written on a screen. One place, so every screen agrees.

// `1842` -> `1,842`.
pub fn thousands(n: i64) -> String {
    let digits = n.abs().to_string();
    let bytes = digits.as_bytes();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if n < 0 {
        out.push('-');
    }
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

// Symbol for an ISO 4217 code. Unknown codes are written as the code and a
// space, which is clumsy but never wrong.
pub fn currency_symbol(code: &str) -> String {
    match code {
        "USD" | "CAD" | "AUD" | "NZD" | "SGD" | "HKD" => "$".into(),
        "GBP" => "£".into(),
        "EUR" => "€".into(),
        other => format!("{other} "),
    }
}

// Whole units, rounded: `388000` cents -> `$3,880`.
pub fn money(cents: i64, currency: &str) -> String {
    let whole = (cents as f64 / 100.0).round() as i64;
    format!("{}{}", currency_symbol(currency), thousands(whole))
}

// With cents: `7918` -> `$79.18`.
pub fn money_exact(cents: i64, currency: &str) -> String {
    format!(
        "{}{}.{:02}",
        currency_symbol(currency),
        thousands(cents / 100),
        (cents % 100).abs()
    )
}

// `3840` seconds -> `1h 04m`; under an hour -> `42m`.
pub fn duration(seconds: i64) -> String {
    let minutes = (seconds as f64 / 60.0).round() as i64;
    if minutes >= 60 {
        format!("{}h {:02}m", minutes / 60, minutes % 60)
    } else {
        format!("{minutes}m")
    }
}

// A percentage with one decimal, dropping a trailing `.0`: `11.5%`, `9%`.
// A length of time set in minutes, as short as it reads: `2h`, `45m`,
// `1h 30m`. For a goal or a limit, where "2h 00m" would be fussy.
pub fn short_minutes(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m:02}m"),
    }
}

pub fn percent1(value: f64) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    if (rounded - rounded.round()).abs() < 1e-9 {
        format!("{}%", rounded.round() as i64)
    } else {
        format!("{rounded:.1}%")
    }
}

// A whole percentage: `38%`.
pub fn percent0(value: f64) -> String {
    format!("{}%", value.round() as i64)
}

// Three-letter weekday, `Wed`. `weekday` counts from Monday = 0.
pub fn weekday_short(weekday: u8) -> &'static str {
    ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][weekday as usize % 7]
}

// Full weekday, `Wednesday`.
pub fn weekday_long(weekday: u8) -> &'static str {
    [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ][weekday as usize % 7]
}

// One-letter weekday for chart axes, `W`.
pub fn weekday_letter(weekday: u8) -> &'static str {
    ["M", "T", "W", "T", "F", "S", "S"][weekday as usize % 7]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_thousands() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(37), "37");
        assert_eq!(thousands(1842), "1,842");
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(thousands(-1500), "-1,500");
    }

    #[test]
    fn money_matches_the_designs() {
        assert_eq!(money(388_000, "USD"), "$3,880");
        assert_eq!(money_exact(7918, "USD"), "$79.18");
        assert_eq!(money(218_400, "GBP"), "£2,184");
        assert_eq!(money(100, "SEK"), "SEK 1");
    }

    #[test]
    fn durations_match_the_designs() {
        assert_eq!(duration(3840), "1h 04m");
        assert_eq!(duration(40_800), "11h 20m");
        assert_eq!(duration(480), "8m");
    }

    #[test]
    fn percentages() {
        assert_eq!(percent1(11.49), "11.5%");
        assert_eq!(percent1(9.02), "9%");
        assert_eq!(percent0(38.07), "38%");
    }
}
