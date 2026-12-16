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

// Where a moment falls against a shop's quiet hours.
enum Quiet {
    // The shop has no quiet hours.
    Off,
    // In them now, with this many seconds until they end.
    Now { ends_in: i64 },
    // Daytime, with this many seconds until they begin.
    Later { starts_in: i64 },
}

fn quiet(settings: &Settings, tz: Tz, now: DateTime<Utc>) -> Quiet {
    if !settings.quiet_hours {
        return Quiet::Off;
    }
    let local = now.with_timezone(&tz);
    let minute = local.hour() * 60 + local.minute();
    let (start, end) = (settings.quiet_start_minutes(), settings.quiet_end_minutes());
    // Quiet hours usually run over midnight: 22:00 to 07:00.
    let in_them = if start < end {
        minute >= start && minute < end
    } else {
        minute >= start || minute < end
    };
    // The next time the clock reads `at` minutes past midnight, from now.
    let seconds_until = |at: u32| {
        let mut day = local.date_naive();
        if minute >= at {
            day += Duration::days(1);
        }
        let then = local_to_utc(
            tz,
            day.and_hms_opt(at / 60, at % 60, 0).expect("valid time"),
        );
        (then - now).num_seconds().max(0)
    };
    if in_them {
        Quiet::Now {
            ends_in: seconds_until(end),
        }
    } else {
        Quiet::Later {
            starts_in: seconds_until(start),
        }
    }
}

// Seconds the device should sleep before its next screen request.
// `settings` and `tz` are the shop's. `None` gives the plain default.
pub fn refresh_seconds(shop: Option<(&Settings, Tz)>, now: DateTime<Utc>, default_seconds: u32) -> u32 {
    let normal = default_seconds.clamp(MIN_SECONDS, MAX_SECONDS);
    let Some((settings, tz)) = shop else {
        return normal;
    };
    match quiet(settings, tz, now) {
        Quiet::Now { ends_in } => (ends_in as u32).clamp(MIN_SECONDS, MAX_SECONDS),
        Quiet::Off | Quiet::Later { .. } => normal,
    }
}

// What to tell a device about a batch of screens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BatchPlan {
    // How many screens to send.
    pub count: usize,
    // `X-Refresh-Seconds`: how long each stays up.
    pub each_seconds: u32,
    // `X-Batch-Seconds`: how old the batch may get before the device
    // fetches again for fresh numbers.
    pub batch_seconds: u32,
}

// Plans a batch. `wanted` is the most screens to send, `each_seconds` the
// usual time per screen and `fresh_seconds` the usual age at which the
// device fetches again.
//
// In quiet hours: one screen, until they end. When quiet hours are near,
// the batch's age is cut to the time left before they begin, so the device
// asks again as they begin and is then told to sleep until morning.
pub fn batch_plan(settings: &Settings, tz: Tz, now: DateTime<Utc>, each_seconds: u32, fresh_seconds: u32, wanted: usize) -> BatchPlan {
    let each = each_seconds.clamp(MIN_SECONDS, MAX_SECONDS);
    let fresh = fresh_seconds.clamp(MIN_SECONDS, MAX_SECONDS);
    let count = wanted.max(1);
    match quiet(settings, tz, now) {
        Quiet::Off => BatchPlan {
            count,
            each_seconds: each,
            batch_seconds: fresh,
        },
        Quiet::Now { ends_in } => {
            let until_morning = (ends_in as u32).clamp(MIN_SECONDS, MAX_SECONDS);
            BatchPlan {
                count: 1,
                each_seconds: until_morning,
                batch_seconds: until_morning,
            }
        }
        Quiet::Later { starts_in } => BatchPlan {
            count,
            each_seconds: each,
            batch_seconds: fresh.min((starts_in as u32).max(MIN_SECONDS)),
        },
    }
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
    fn a_batch_is_five_by_day_and_one_at_night() {
        let s = Settings::default();
        let plan = |settings: &Settings, when: &str, wanted: usize| batch_plan(settings, NY, at(when), 600, 3000, wanted);
        let day = |count: usize, batch_seconds: u32| BatchPlan {
            count,
            each_seconds: 600,
            batch_seconds,
        };
        // 14:30 in New York: five screens, ten minutes each, fresh for fifty.
        assert_eq!(plan(&s, "2026-12-09T19:30:00Z", 5), day(5, 3000));
        // A shop with three screens sends three; none is rounded up to one.
        assert_eq!(plan(&s, "2026-12-09T19:30:00Z", 3), day(3, 3000));
        assert_eq!(plan(&s, "2026-12-09T19:30:00Z", 0), day(1, 3000));
        // 23:00: one screen, kept until 07:00.
        assert_eq!(
            plan(&s, "2026-12-10T04:00:00Z", 5),
            BatchPlan {
                count: 1,
                each_seconds: 8 * 3600,
                batch_seconds: 8 * 3600
            }
        );
        // 21:35: quiet hours begin in 25 minutes. Still five screens, but
        // they go stale then, so the device asks again as the night begins.
        assert_eq!(plan(&s, "2026-12-10T02:35:00Z", 5), day(5, 25 * 60));
        // 21:59:30: never less than a minute.
        assert_eq!(plan(&s, "2026-12-10T02:59:30Z", 5), day(5, 60));
        // 07:00 sharp: a full day ahead, so the usual fifty minutes.
        assert_eq!(plan(&s, "2026-12-10T12:00:00Z", 5), day(5, 3000));
        // No quiet hours: always the full batch.
        let awake = Settings {
            quiet_hours: false,
            ..Settings::default()
        };
        assert_eq!(plan(&awake, "2026-12-10T04:00:00Z", 5), day(5, 3000));
    }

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
