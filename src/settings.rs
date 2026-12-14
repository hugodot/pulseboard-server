//! What a shop can change about its screens. Stored as one JSON document per
//! shop; anything missing takes the default here.

use serde::{Deserialize, Serialize};

use crate::error::{Result, invalid};
use crate::metrics::{ScreenKind, Thresholds};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The screens to show, in order. DOWN steps through them.
    pub screens: Vec<ScreenKind>,
    /// An order is late once it is paid and unshipped for longer than this.
    pub handling_days: u32,
    /// The time orders must ship by, shown on the late-orders screen.
    pub ship_cutoff: String,
    /// Gorgias tags that mark a "where is my order?" ticket.
    pub wismo_tags: Vec<String>,
    /// Overnight, the device sleeps until `quiet_end` instead of waking
    /// every ten minutes. Times are in the shop's time zone.
    pub quiet_hours: bool,
    pub quiet_start: String,
    pub quiet_end: String,
    pub thresholds: Thresholds,
    /// The first-reply goal shown on the response screen.
    pub reply_goal_minutes: u32,
    /// The target line on the ad return screen.
    pub ad_return_target: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            screens: ScreenKind::PILOT_ORDER.to_vec(),
            handling_days: 2,
            ship_cutoff: "16:00".into(),
            wismo_tags: [
                "order-status",
                "wismo",
                "shipping",
                "tracking",
                "where-is-my-order",
            ]
            .map(String::from)
            .to_vec(),
            quiet_hours: true,
            quiet_start: "22:00".into(),
            quiet_end: "07:00".into(),
            thresholds: Thresholds::default(),
            reply_goal_minutes: 60,
            ad_return_target: 4.0,
        }
    }
}

/// `"16:00"` -> minutes after midnight.
pub fn parse_hhmm(text: &str) -> Option<u32> {
    let (h, m) = text.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60 && text.trim().len() <= 5).then_some(h * 60 + m)
}

impl Settings {
    /// Refuse values a screen could not show sensibly.
    pub fn validate(&self) -> Result<()> {
        if self.screens.is_empty() {
            return Err(invalid("choose at least one screen"));
        }
        let mut seen = std::collections::HashSet::new();
        if !self.screens.iter().all(|s| seen.insert(*s)) {
            return Err(invalid("a screen is listed twice"));
        }
        if !(1..=30).contains(&self.handling_days) {
            return Err(invalid("handling time must be 1 to 30 days"));
        }
        for (name, value) in [
            ("ship-by time", &self.ship_cutoff),
            ("quiet hours start", &self.quiet_start),
            ("quiet hours end", &self.quiet_end),
        ] {
            if parse_hhmm(value).is_none() {
                return Err(invalid(format!("{name} must be a time like 16:00")));
            }
        }
        if self.quiet_hours && self.quiet_start == self.quiet_end {
            return Err(invalid("quiet hours must start and end at different times"));
        }
        if !(1..=24 * 60).contains(&self.reply_goal_minutes) {
            return Err(invalid(
                "the reply goal must be between 1 minute and 24 hours",
            ));
        }
        if !(0.1..=100.0).contains(&self.ad_return_target) {
            return Err(invalid("the ad return target must be between 0.1 and 100"));
        }
        if self
            .wismo_tags
            .iter()
            .any(|t| t.trim().is_empty() || t.len() > 80)
        {
            return Err(invalid("a tag is empty or too long"));
        }
        Ok(())
    }

    pub fn quiet_start_minutes(&self) -> u32 {
        parse_hhmm(&self.quiet_start).unwrap_or(22 * 60)
    }

    pub fn quiet_end_minutes(&self) -> u32 {
        parse_hhmm(&self.quiet_end).unwrap_or(7 * 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid_and_lead_with_late_orders() {
        let s = Settings::default();
        s.validate().unwrap();
        assert_eq!(s.screens[0], ScreenKind::LateOrders);
        assert_eq!(s.screens.len(), 12);
        assert_eq!(
            (s.quiet_start_minutes(), s.quiet_end_minutes()),
            (22 * 60, 7 * 60)
        );
    }

    #[test]
    fn missing_fields_take_defaults() {
        let s: Settings = serde_json::from_str(r#"{"handling_days": 3}"#).unwrap();
        assert_eq!(s.handling_days, 3);
        assert_eq!(s.ship_cutoff, "16:00");
        assert_eq!(s.thresholds.late_orders, Some(10));
    }

    #[test]
    fn bad_values_are_refused() {
        let bad = |f: fn(&mut Settings)| {
            let mut s = Settings::default();
            f(&mut s);
            s.validate().is_err()
        };
        assert!(bad(|s| s.screens.clear()));
        assert!(bad(|s| s.screens.push(ScreenKind::LateOrders)));
        assert!(bad(|s| s.handling_days = 0));
        assert!(bad(|s| s.ship_cutoff = "4pm".into()));
        assert!(bad(|s| s.quiet_end = "22:00".into()));
        assert!(bad(|s| s.ad_return_target = 0.0));
    }

    #[test]
    fn times_parse() {
        assert_eq!(parse_hhmm("07:00"), Some(420));
        assert_eq!(parse_hhmm("7:05"), Some(425));
        assert_eq!(parse_hhmm("24:00"), None);
        assert_eq!(parse_hhmm("noon"), None);
    }
}
