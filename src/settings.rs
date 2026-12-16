//! What a shop can change about its screens. Stored as one JSON document per
//! shop; anything missing takes the default here, and anything this version
//! no longer knows is ignored.

use serde::{Deserialize, Serialize};

use crate::error::{Result, invalid};
use crate::metrics::{ScreenKind, Thresholds};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    // The screens to show, in order. DOWN steps through them.
    #[serde(deserialize_with = "known_screens")]
    pub screens: Vec<ScreenKind>,
    // Move on to the next screen at every timed update (about every ten
    // minutes), so the display works through the list by itself. Off, it
    // stays on one screen until DOWN is pressed.
    pub rotate_screens: bool,
    // An order is late once it is paid and unshipped for longer than this.
    pub handling_days: u32,
    // The time orders must ship by, shown on the late-orders screen.
    pub ship_cutoff: String,
    // Gorgias tags that mark a "where is my order?" ticket.
    pub wismo_tags: Vec<String>,
    // Overnight, the device sleeps until `quiet_end` instead of waking
    // every ten minutes. Times are in the shop's time zone.
    pub quiet_hours: bool,
    pub quiet_start: String,
    pub quiet_end: String,
    pub thresholds: Thresholds,
    // The first-reply goal shown on the response screen.
    pub reply_goal_minutes: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            // The order the previews are numbered in. The device shows the
            // first five (see `http::screens::BATCH_SCREENS`).
            screens: ScreenKind::ALL.to_vec(),
            rotate_screens: true,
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
        }
    }
}

// Read the screen list, dropping any screen this version does not have. A
// saved list can name a screen that has since been removed; that must not
// stop the shop's settings loading.
fn known_screens<'de, D: serde::Deserializer<'de>>(deserializer: D) -> std::result::Result<Vec<ScreenKind>, D::Error> {
    let keys = Vec::<String>::deserialize(deserializer)?;
    Ok(keys
        .iter()
        .filter_map(|key| ScreenKind::from_key(key))
        .collect())
}

// `"16:00"` -> minutes after midnight.
pub fn parse_hhmm(text: &str) -> Option<u32> {
    let (h, m) = text.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60 && text.trim().len() <= 5).then_some(h * 60 + m)
}

impl Settings {
    // Refuse values a screen could not show sensibly.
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
    fn defaults_are_valid_and_follow_the_preview_order() {
        let s = Settings::default();
        s.validate().unwrap();
        // The order the drafts are numbered in, so the five a device is
        // sent are the first five drafts.
        assert_eq!(s.screens, ScreenKind::ALL.to_vec());
        assert_eq!(s.screens[0], ScreenKind::SalesToday);
        assert_eq!(s.screens.len(), 10);
    }

    #[test]
    fn settings_saved_by_an_older_version_still_load() {
        // Saved when there were Ad return and Conversion screens, and Ad
        // return had its own settings.
        let saved = r#"{"screens": ["late_orders", "ad_return", "conversion", "topics"],
                        "ad_return_target": 4.0,
                        "thresholds": {"late_orders": 10, "ad_return_below_target": true}}"#;
        let s: Settings = serde_json::from_str(saved).unwrap();
        assert_eq!(s.screens, vec![ScreenKind::LateOrders, ScreenKind::Topics]);
        assert_eq!(s.thresholds.late_orders, Some(10));
        s.validate().unwrap();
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
    }

    #[test]
    fn times_parse() {
        assert_eq!(parse_hhmm("07:00"), Some(420));
        assert_eq!(parse_hhmm("7:05"), Some(425));
        assert_eq!(parse_hhmm("24:00"), None);
        assert_eq!(parse_hhmm("noon"), None);
    }
}
