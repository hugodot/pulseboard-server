//! The numbers each screen shows, as one typed struct per screen.
//!
//! A struct here is everything a renderer needs: it does no queries and
//! reads no clock. The structs are computed from warehouse rows and saved as
//! snapshots, so a device request only ever renders.
//!
//! Each struct has an `example()`: the numbers of the example store on
//! Wednesday 9 December 2026 at 14:30. The designs show them, the fixture
//! warehouse is built to produce them, and the tests hold the two together.

pub mod best_sellers;
pub mod compute;
pub mod customers;
pub mod format;
pub mod late_orders;
pub mod orders;
pub mod refunds;
pub mod response;
pub mod sales_today;
pub mod satisfaction;
pub mod this_week;
pub mod time;
pub mod topics;
pub mod where_is_it;

pub use best_sellers::{BestSellers, Seller};
pub use customers::Customers;
pub use late_orders::LateOrders;
pub use refunds::Refunds;
pub use response::Response;
pub use sales_today::SalesToday;
pub use satisfaction::Satisfaction;
pub use this_week::ThisWeek;
pub use time::TimeFrame;
pub use topics::Topics;
pub use where_is_it::WhereIsIt;

use serde::{Deserialize, Serialize};

// The ten data screens, in the order they are numbered. Every one is worked
// out from the warehouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenKind {
    SalesToday,
    LateOrders,
    WhereIsIt,
    Response,
    Refunds,
    ThisWeek,
    BestSellers,
    Customers,
    Satisfaction,
    Topics,
}

impl ScreenKind {
    pub const ALL: [ScreenKind; 10] = [
        ScreenKind::SalesToday,
        ScreenKind::LateOrders,
        ScreenKind::WhereIsIt,
        ScreenKind::Response,
        ScreenKind::Refunds,
        ScreenKind::ThisWeek,
        ScreenKind::BestSellers,
        ScreenKind::Customers,
        ScreenKind::Satisfaction,
        ScreenKind::Topics,
    ];

    // The name used in settings, snapshots and file names: `late_orders`.
    pub fn key(self) -> &'static str {
        match self {
            ScreenKind::SalesToday => "sales_today",
            ScreenKind::LateOrders => "late_orders",
            ScreenKind::WhereIsIt => "where_is_it",
            ScreenKind::Response => "response",
            ScreenKind::Refunds => "refunds",
            ScreenKind::ThisWeek => "this_week",
            ScreenKind::BestSellers => "best_sellers",
            ScreenKind::Customers => "customers",
            ScreenKind::Satisfaction => "satisfaction",
            ScreenKind::Topics => "topics",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.key() == key)
    }

    // The name an owner reads: `Late orders`.
    pub fn title(self) -> &'static str {
        match self {
            ScreenKind::SalesToday => "Sales today",
            ScreenKind::LateOrders => "Late orders",
            ScreenKind::WhereIsIt => "Where is it?",
            ScreenKind::Response => "Response",
            ScreenKind::Refunds => "Refunds",
            ScreenKind::ThisWeek => "This week",
            ScreenKind::BestSellers => "Best sellers",
            ScreenKind::Customers => "Customers",
            ScreenKind::Satisfaction => "Satisfaction",
            ScreenKind::Topics => "Topics",
        }
    }

    // One line for the settings page.
    pub fn summary(self) -> &'static str {
        match self {
            ScreenKind::SalesToday => "Sales so far today against the same weekday last week.",
            ScreenKind::LateOrders => "Paid orders not shipped within your handling time.",
            ScreenKind::WhereIsIt => "Tickets asking where an order is.",
            ScreenKind::Response => "How fast customers get a first reply, and who is waiting.",
            ScreenKind::Refunds => "Refund rate and the items refunded most.",
            ScreenKind::ThisWeek => "Sales per day for the last 7 days against the 7 before.",
            ScreenKind::BestSellers => "Top 5 products by units, with the biggest rise and drop.",
            ScreenKind::Customers => "Share of orders from returning customers.",
            ScreenKind::Satisfaction => "Support ratings from Gorgias surveys.",
            ScreenKind::Topics => "The tags on the most tickets.",
        }
    }

    // Its number, 1 to 10.
    pub fn number(self) -> usize {
        Self::ALL.iter().position(|k| *k == self).expect("in ALL") + 1
    }
}

// One screen's numbers, whichever screen it is. This is what a snapshot holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "screen", content = "data", rename_all = "snake_case")]
pub enum ScreenData {
    SalesToday(SalesToday),
    LateOrders(LateOrders),
    WhereIsIt(WhereIsIt),
    Response(Response),
    Refunds(Refunds),
    ThisWeek(ThisWeek),
    BestSellers(BestSellers),
    Customers(Customers),
    Satisfaction(Satisfaction),
    Topics(Topics),
}

impl ScreenData {
    pub fn kind(&self) -> ScreenKind {
        match self {
            ScreenData::SalesToday(_) => ScreenKind::SalesToday,
            ScreenData::LateOrders(_) => ScreenKind::LateOrders,
            ScreenData::WhereIsIt(_) => ScreenKind::WhereIsIt,
            ScreenData::Response(_) => ScreenKind::Response,
            ScreenData::Refunds(_) => ScreenKind::Refunds,
            ScreenData::ThisWeek(_) => ScreenKind::ThisWeek,
            ScreenData::BestSellers(_) => ScreenKind::BestSellers,
            ScreenData::Customers(_) => ScreenKind::Customers,
            ScreenData::Satisfaction(_) => ScreenKind::Satisfaction,
            ScreenData::Topics(_) => ScreenKind::Topics,
        }
    }

    // The example store's numbers for a screen.
    pub fn example(kind: ScreenKind) -> Self {
        match kind {
            ScreenKind::SalesToday => ScreenData::SalesToday(SalesToday::example()),
            ScreenKind::LateOrders => ScreenData::LateOrders(LateOrders::example()),
            ScreenKind::WhereIsIt => ScreenData::WhereIsIt(WhereIsIt::example()),
            ScreenKind::Response => ScreenData::Response(Response::example()),
            ScreenKind::Refunds => ScreenData::Refunds(Refunds::example()),
            ScreenKind::ThisWeek => ScreenData::ThisWeek(ThisWeek::example()),
            ScreenKind::BestSellers => ScreenData::BestSellers(BestSellers::example()),
            ScreenKind::Customers => ScreenData::Customers(Customers::example()),
            ScreenKind::Satisfaction => ScreenData::Satisfaction(Satisfaction::example()),
            ScreenKind::Topics => ScreenData::Topics(Topics::example()),
        }
    }

    // Has this screen's number crossed the shop's limit? Then this is the
    // warning, in words, that takes the place of the screen's subtitle:
    // "Over your limit of 10". One short line. `None` when all is well, or
    // the shop set no limit.
    pub fn limit_warning(&self, t: &Thresholds) -> Option<String> {
        match self {
            ScreenData::LateOrders(m) => t
                .late_orders
                .filter(|max| m.late > *max)
                .map(|max| format!("Over your limit of {max}")),
            ScreenData::Response(m) => match (m.median_first_reply_secs, t.first_reply_minutes) {
                (Some(secs), Some(max)) if secs > max as i64 * 60 => Some(format!("Over your goal of {}", format::short_minutes(max))),
                _ => None,
            },
            ScreenData::WhereIsIt(m) => t
                .wismo_today
                .filter(|max| m.today > *max)
                .map(|max| format!("Over your limit of {max} today")),
            ScreenData::Refunds(m) => match (m.rate_percent(), t.refund_rate_percent) {
                (Some(rate), Some(max)) if rate > max => Some(format!("Over your limit of {}", format::percent1(max))),
                _ => None,
            },
            ScreenData::Satisfaction(m) => match (m.average(), t.rating_below) {
                (Some(average), Some(min)) if average < min => Some(format!("Below your limit of {min:.1}")),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn is_over_limit(&self, t: &Thresholds) -> bool {
        self.limit_warning(t).is_some()
    }
}

// The limits past which a screen warns. `None` switches a limit off.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Thresholds {
    // More late orders than this.
    pub late_orders: Option<u32>,
    // A median first reply slower than this many minutes.
    pub first_reply_minutes: Option<u32>,
    // More "where is my order?" tickets today than this.
    pub wismo_today: Option<u32>,
    // A refund rate above this, in percent.
    pub refund_rate_percent: Option<f64>,
    // A support rating below this, out of 5.
    pub rating_below: Option<f64>,
}

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            late_orders: Some(10),
            first_reply_minutes: Some(120),
            wismo_today: None,
            refund_rate_percent: None,
            rating_below: None,
        }
    }
}

impl Thresholds {
    // No screen ever warns. Used to compare with the designs.
    pub fn none() -> Self {
        Self {
            late_orders: None,
            first_reply_minutes: None,
            wismo_today: None,
            refund_rate_percent: None,
            rating_below: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip() {
        for kind in ScreenKind::ALL {
            assert_eq!(ScreenKind::from_key(kind.key()), Some(kind));
        }
        // Screens that were designed or built once, and are gone.
        for gone in ["running_low", "ad_return", "conversion"] {
            assert_eq!(ScreenKind::from_key(gone), None);
        }
    }

    #[test]
    fn snapshots_round_trip_through_json() {
        for kind in ScreenKind::ALL {
            let data = ScreenData::example(kind);
            let json = serde_json::to_string(&data).unwrap();
            assert_eq!(serde_json::from_str::<ScreenData>(&json).unwrap(), data);
            assert_eq!(data.kind(), kind);
        }
    }

    #[test]
    fn the_screens_are_numbered_in_order() {
        for (i, kind) in ScreenKind::ALL.iter().enumerate() {
            assert_eq!(kind.number(), i + 1);
        }
    }

    #[test]
    fn a_screen_over_its_limit_says_so_in_words() {
        let t = Thresholds::default();
        // The example store has 12 late orders against a limit of 10.
        let late = ScreenData::example(ScreenKind::LateOrders);
        assert_eq!(
            late.limit_warning(&t).as_deref(),
            Some("Over your limit of 10")
        );
        assert!(late.is_over_limit(&t));
        assert!(!late.is_over_limit(&Thresholds::none()));
        // Its median first reply, 1h 04m, is inside the 2 hour goal.
        let response = ScreenData::example(ScreenKind::Response);
        assert_eq!(response.limit_warning(&t), None);
        // Tighten every limit until each of the five warns.
        let strict = Thresholds {
            late_orders: Some(3),
            first_reply_minutes: Some(45),
            wismo_today: Some(5),
            refund_rate_percent: Some(2.5),
            rating_below: Some(4.8),
        };
        let warning = |kind| ScreenData::example(kind).limit_warning(&strict);
        assert_eq!(
            warning(ScreenKind::LateOrders).as_deref(),
            Some("Over your limit of 3")
        );
        assert_eq!(
            warning(ScreenKind::Response).as_deref(),
            Some("Over your goal of 45m")
        );
        assert_eq!(
            warning(ScreenKind::WhereIsIt).as_deref(),
            Some("Over your limit of 5 today")
        );
        assert_eq!(
            warning(ScreenKind::Refunds).as_deref(),
            Some("Over your limit of 2.5%")
        );
        assert_eq!(
            warning(ScreenKind::Satisfaction).as_deref(),
            Some("Below your limit of 4.8")
        );
        // The other five have no limit to pass.
        for kind in [
            ScreenKind::SalesToday,
            ScreenKind::ThisWeek,
            ScreenKind::BestSellers,
            ScreenKind::Customers,
            ScreenKind::Topics,
        ] {
            assert_eq!(warning(kind), None);
        }
    }
}
