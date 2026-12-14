//! The normalized numbers a dashboard renders. Upstream clients (Shopify via
//! Upcroft, Gorgias) map into this; renderers only ever see this struct.

#[derive(Clone, Debug, Default)]
pub struct Metrics {
    /// Today's revenue in minor units (e.g. cents), shop currency.
    pub revenue_today_minor: u64,
    /// ISO 4217 currency code, e.g. `USD`.
    pub currency: String,
    pub orders_today: u32,
    /// Helpdesk tickets resolved in the last 7 days.
    pub support_resolved_week: u32,
    /// Helpdesk tickets still open.
    pub support_open: u32,
    /// Short freshness label for the footer, e.g. `UPDATED 14:05`.
    pub updated_label: String,
}

impl Metrics {
    /// Demo numbers, used until a real upstream is wired up.
    pub fn sample() -> Self {
        Self {
            revenue_today_minor: 184_230,
            currency: "USD".into(),
            orders_today: 37,
            support_resolved_week: 128,
            support_open: 6,
            updated_label: "DEMO DATA".into(),
        }
    }
    
    /// Revenue formatted for the panel, e.g. `$1,842`. Whole units only — the
    /// 5× font is for the headline number, not cents.
    pub fn revenue_today_label(&self) -> String {
        let whole = self.revenue_today_minor / 100;
        let symbol = match self.currency.as_str() {
            "USD" | "CAD" | "AUD" => "$",
            "GBP" => "GBP ",
            "EUR" => "EUR ",
            _ => "",
        };
        format!("{symbol}{}", group_thousands(whole))
    }
}

/// `1842` -> `1,842`. The font has no comma-group logic, so do it here.
fn group_thousands(n: u64) -> String {
    let digits = n.to_string();
    let bytes = digits.as_bytes();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_thousands() {
        assert_eq!(group_thousands(0), "0");
        assert_eq!(group_thousands(37), "37");
        assert_eq!(group_thousands(1842), "1,842");
        assert_eq!(group_thousands(1_234_567), "1,234,567");
    }

    #[test]
    fn revenue_label_uses_symbol_and_whole_units() {
        let m = Metrics {
            revenue_today_minor: 184_230,
            currency: "USD".into(),
            ..Default::default()
        };
        assert_eq!(m.revenue_today_label(), "$1,842");
    }
}
