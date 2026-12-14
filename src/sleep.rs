//! How long to tell the device to sleep (`X-Refresh-Seconds`).
//!
//! Normally the default (ten minutes). During a shop's quiet hours the
//! device is told to sleep until they end, so it is not waking all night to
//! redraw numbers nobody is looking at. The protocol clamps the value to
//! 60 seconds .. 24 hours.

use chrono::{DateTime, Duration, Timelike, Utc};
use chrono_tz::Tz;

use crate::metrics::time::local_to_utc;
use crate::settings::Settings;

pub const MIN_SECONDS: u32 = 60;
pub const MAX_SECONDS: u32 = 24 * 60 * 60;

/// Seconds the device should sleep before its next screen request.
/// `settings` and `tz` are the shop's; a device with no shop passes `None`.
pub fn refresh_seconds(
    shop: Option<(&Settings, Tz)>,
    now: DateTime<Utc>,
    default_seconds: u32,
) -> u32 {
    let normal = default_seconds.clamp(MIN_SECONDS, MAX_SECONDS);
    let Some((settings, tz)) = shop else {
        return normal;
    };
    if !settings.quiet_hours {
        return normal;
    }
    let local = now.with_timezone(&tz);
    let minute = local.hour() * 60 + local.minute();
    let (start, end) = (settings.quiet_start_minutes(), settings.quiet_end_minutes());
    // Quiet hours usually run over midnight: 22:00 to 07:00.
    let quiet = if start < end {
        minute >= start && minute < end
    } else {
        minute >= start || minute < end
    };
    if !quiet {
        return normal;
    }
    let mut ends_on = local.date_naive();
    if minute >= end {
        ends_on += Duration::days(1);
    }
    let ends_at = local_to_utc(
        tz,
        ends_on
            .and_hms_opt(end / 60, end % 60, 0)
            .expect("valid time"),
    );
    ((ends_at - now).num_seconds().max(0) as u32).clamp(MIN_SECONDS, MAX_SECONDS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(text)
            .unwrap()
            .with_timezone(&Utc)
    }

    const NY: Tz = chrono_tz::America::New_York;

    #[test]
    fn daytime_gets_the_default_clamped() {
        let s = Settings::default();
        let noon = at("2026-12-09T17:00:00Z");
        assert_eq!(refresh_seconds(Some((&s, NY)), noon, 600), 600);
        assert_eq!(refresh_seconds(Some((&s, NY)), noon, 5), MIN_SECONDS);
        assert_eq!(refresh_seconds(Some((&s, NY)), noon, 999_999), MAX_SECONDS);
        assert_eq!(refresh_seconds(None, noon, 600), 600);
    }

    #[test]
    fn at_ten_at_night_the_device_sleeps_until_seven() {
        let s = Settings::default();
        // 22:00 in New York is 03:00 UTC the next day.
        assert_eq!(
            refresh_seconds(Some((&s, NY)), at("2026-12-10T03:00:00Z"), 600),
            9 * 3600
        );
        // 02:30 at night: four and a half hours left.
        assert_eq!(
            refresh_seconds(Some((&s, NY)), at("2026-12-10T07:30:00Z"), 600),
            4 * 3600 + 1800
        );
        // 06:59:30: under a minute left, but never less than the minimum.
        assert_eq!(
            refresh_seconds(Some((&s, NY)), at("2026-12-10T11:59:30Z"), 600),
            MIN_SECONDS
        );
        // 07:00 sharp: the day has started.
        assert_eq!(
            refresh_seconds(Some((&s, NY)), at("2026-12-10T12:00:00Z"), 600),
            600
        );
        // 21:59: not yet.
        assert_eq!(
            refresh_seconds(Some((&s, NY)), at("2026-12-10T02:59:00Z"), 600),
            600
        );
    }

    #[test]
    fn quiet_hours_can_be_within_one_day_or_off() {
        let mut s = Settings {
            quiet_start: "13:00".into(),
            quiet_end: "14:00".into(),
            ..Settings::default()
        };
        assert_eq!(
            refresh_seconds(Some((&s, NY)), at("2026-12-09T18:30:00Z"), 600),
            1800
        );
        assert_eq!(
            refresh_seconds(Some((&s, NY)), at("2026-12-09T19:30:00Z"), 600),
            600
        );
        s.quiet_hours = false;
        assert_eq!(
            refresh_seconds(Some((&s, NY)), at("2026-12-09T18:30:00Z"), 600),
            600
        );
    }

    #[test]
    fn the_shops_time_zone_decides() {
        let s = Settings::default();
        // 03:00 UTC is 14:00 in Sydney: daytime there.
        assert_eq!(
            refresh_seconds(
                Some((&s, chrono_tz::Australia::Sydney)),
                at("2026-12-10T03:00:00Z"),
                600
            ),
            600
        );
    }
}
