//! Time boundaries for a shop.
//!
//! "Today" is the store's local day, but the warehouse keeps UTC. Every
//! boundary a query needs (local midnight, seven days back, the same time
//! last week) is worked out here and bound as a parameter, so the SQL has no
//! date arithmetic and stays portable.

use chrono::{
    DateTime, Datelike, Duration, LocalResult, NaiveDate, NaiveDateTime, TimeZone, Timelike, Utc,
};
use chrono_tz::Tz;

#[derive(Clone, Debug)]
pub struct TimeFrame {
    pub tz: Tz,
    /// The moment the numbers are for: the warehouse's last build time.
    pub now: DateTime<Utc>,
    today: NaiveDate,
}

/// A local wall-clock time as UTC. A time skipped by a clock change moves
/// forward to the first real time; a repeated one takes the earlier.
pub fn local_to_utc(tz: Tz, local: NaiveDateTime) -> DateTime<Utc> {
    let mut candidate = local;
    for _ in 0..8 {
        match tz.from_local_datetime(&candidate) {
            LocalResult::Single(t) => return t.with_timezone(&Utc),
            LocalResult::Ambiguous(earlier, _) => return earlier.with_timezone(&Utc),
            LocalResult::None => candidate += Duration::minutes(30),
        }
    }
    Utc.from_utc_datetime(&local)
}

impl TimeFrame {
    pub fn new(tz: Tz, now: DateTime<Utc>) -> Self {
        Self {
            tz,
            now,
            today: now.with_timezone(&tz).date_naive(),
        }
    }

    /// The local date `offset` days from today: 0 is today, -1 yesterday.
    pub fn date(&self, offset: i64) -> NaiveDate {
        self.today + Duration::days(offset)
    }

    /// Local midnight at the start of the day `offset` days from today.
    pub fn day_start(&self, offset: i64) -> DateTime<Utc> {
        local_to_utc(
            self.tz,
            self.date(offset).and_hms_opt(0, 0, 0).expect("midnight"),
        )
    }

    pub fn today_start(&self) -> DateTime<Utc> {
        self.day_start(0)
    }

    /// Start of the last seven complete days.
    pub fn week_start(&self) -> DateTime<Utc> {
        self.day_start(-7)
    }

    /// Start of the seven days before those.
    pub fn prev_week_start(&self) -> DateTime<Utc> {
        self.day_start(-14)
    }

    /// The same clock time `days` days ago: 14:30 today -> 14:30 last week.
    pub fn same_time_days_ago(&self, days: i64) -> DateTime<Utc> {
        let local = self.now.with_timezone(&self.tz).naive_local() - Duration::days(days);
        local_to_utc(self.tz, local)
    }

    /// Today's weekday, Monday = 0.
    pub fn weekday(&self) -> u8 {
        self.today.weekday().num_days_from_monday() as u8
    }

    /// Weekday of the day `offset` days from today, Monday = 0.
    pub fn weekday_of(&self, offset: i64) -> u8 {
        self.date(offset).weekday().num_days_from_monday() as u8
    }

    /// The local time of day of `now`, in hours: 14.5 is 14:30.
    pub fn now_hour(&self) -> f64 {
        let local = self.now.with_timezone(&self.tz);
        local.hour() as f64 + local.minute() as f64 / 60.0 + local.second() as f64 / 3600.0
    }

    /// Which local day a moment falls in, as an offset from today.
    pub fn day_offset(&self, at: DateTime<Utc>) -> i64 {
        (at.with_timezone(&self.tz).date_naive() - self.today).num_days()
    }

    /// The local hour of day a moment falls in, 0 to 23.
    pub fn hour_of(&self, at: DateTime<Utc>) -> u32 {
        at.with_timezone(&self.tz).hour()
    }

    /// `now` in the store's time, for the footer: `14:30`.
    pub fn updated_label(&self) -> String {
        self.now.with_timezone(&self.tz).format("%H:%M").to_string()
    }

    /// `now` with its weekday, for "Data delayed": `Tuesday 11:05`.
    pub fn updated_long_label(&self) -> String {
        self.now
            .with_timezone(&self.tz)
            .format("%A %H:%M")
            .to_string()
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

    #[test]
    fn today_follows_the_stores_clock_not_utc() {
        // 02:30 UTC on the 10th is still 21:30 on the 9th in New York.
        let f = TimeFrame::new(chrono_tz::America::New_York, at("2026-12-10T02:30:00Z"));
        assert_eq!(f.date(0).to_string(), "2026-12-09");
        assert_eq!(f.today_start(), at("2026-12-09T05:00:00Z"));
        assert_eq!(f.weekday(), 2);
        assert_eq!(f.now_hour(), 21.5);
        assert_eq!(f.updated_label(), "21:30");
        assert_eq!(f.day_offset(at("2026-12-09T04:59:59Z")), -1);
        assert_eq!(f.hour_of(at("2026-12-09T19:45:00Z")), 14);
    }

    #[test]
    fn weeks_are_seven_local_days() {
        let f = TimeFrame::new(chrono_tz::Australia::Sydney, at("2026-12-09T03:30:00Z"));
        assert_eq!(f.date(0).to_string(), "2026-12-09");
        assert_eq!(f.week_start(), at("2026-12-01T13:00:00Z"));
        assert_eq!(f.prev_week_start(), at("2026-11-24T13:00:00Z"));
        assert_eq!(f.same_time_days_ago(7), at("2026-12-02T03:30:00Z"));
    }

    #[test]
    fn a_clock_change_keeps_days_whole() {
        // US clocks go back on 1 Nov 2026: that local day is 25 hours long.
        let f = TimeFrame::new(chrono_tz::America::New_York, at("2026-11-03T15:00:00Z"));
        let sunday = f.day_start(-2);
        let monday = f.day_start(-1);
        assert_eq!((monday - sunday).num_hours(), 25);
        // The same clock time a week earlier is 167 or 169 hours away, not 168.
        assert_eq!((f.now - f.same_time_days_ago(7)).num_hours(), 169);
    }

    #[test]
    fn a_skipped_midnight_moves_forward() {
        // Clocks in Beirut jump from 00:00 to 01:00 at the start of DST.
        let tz = chrono_tz::Asia::Beirut;
        let local = NaiveDate::from_ymd_opt(2026, 3, 29)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap();
        let utc = local_to_utc(tz, local);
        assert_eq!(
            utc.with_timezone(&tz).date_naive().to_string(),
            "2026-03-29"
        );
    }
}
