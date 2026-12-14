//! The numbers each screen shows, as one typed struct per screen.
//!
//! A struct here is everything a renderer needs: it does no queries and
//! reads no clock. The structs are computed from warehouse rows and saved as
//! snapshots, so a device request only ever renders.
//!
//! Each struct has an `example()`: the numbers of the example store on
//! Wednesday 9 December 2026 at 14:30. The designs show them, the fixture
//! warehouse is built to produce them, and the tests hold the two together.

pub mod ad_return;
pub mod best_sellers;
pub mod compute;
pub mod conversion;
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

pub use ad_return::AdReturn;
pub use best_sellers::{BestSellers, Seller};
pub use conversion::Conversion;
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

/// The twelve data screens. The order here is the numbering in the designs.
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
    AdReturn,
    Conversion,
}

impl ScreenKind {
    pub const ALL: [ScreenKind; 12] = [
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
        ScreenKind::AdReturn,
        ScreenKind::Conversion,
    ];

    /// What a new shop sees, in order. The three an owner can't get from
    /// their phone come first.
    pub const PILOT_ORDER: [ScreenKind; 12] = [
        ScreenKind::LateOrders,
        ScreenKind::WhereIsIt,
        ScreenKind::Response,
        ScreenKind::SalesToday,
        ScreenKind::Refunds,
        ScreenKind::ThisWeek,
        ScreenKind::BestSellers,
        ScreenKind::Customers,
        ScreenKind::Satisfaction,
        ScreenKind::Topics,
        ScreenKind::AdReturn,
        ScreenKind::Conversion,
    ];

    /// The name used in settings, snapshots and file names: `late_orders`.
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
            ScreenKind::AdReturn => "ad_return",
            ScreenKind::Conversion => "conversion",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.key() == key)
    }

    /// The name an owner reads: `Late orders`.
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
            ScreenKind::AdReturn => "Ad return",
            ScreenKind::Conversion => "Conversion",
        }
    }

    /// One line for the settings page.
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
            ScreenKind::AdReturn => "Sales per dollar of Meta and Google ads.",
            ScreenKind::Conversion => "Share of store visits that end in an order.",
        }
    }

    /// Position in the designs, 1 to 12.
    pub fn number(self) -> usize {
        Self::ALL.iter().position(|k| *k == self).expect("in ALL") + 1
    }

    /// What must be connected before the screen has anything to show.
    pub fn needs(self) -> Needs {
        match self {
            ScreenKind::AdReturn => Needs::AdAccount,
            ScreenKind::Conversion => Needs::Shopify,
            _ => Needs::Warehouse,
        }
    }
}

/// Where a screen's numbers come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Needs {
    /// The warehouse alone. Every shop has it.
    Warehouse,
    /// At least one connected ad account (Meta or Google).
    AdAccount,
    /// A direct Shopify connection, for ShopifyQL.
    Shopify,
}

/// One screen's numbers, whichever screen it is. This is what a snapshot holds.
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
    AdReturn(AdReturn),
    Conversion(Conversion),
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
            ScreenData::AdReturn(_) => ScreenKind::AdReturn,
            ScreenData::Conversion(_) => ScreenKind::Conversion,
        }
    }

    /// The example store's numbers for a screen.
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
            ScreenKind::AdReturn => ScreenData::AdReturn(AdReturn::example()),
            ScreenKind::Conversion => ScreenData::Conversion(Conversion::example()),
        }
    }

    /// Has this screen's number crossed the shop's threshold? Then it gets
    /// the black header: quiet when fine, loud when not.
    pub fn is_loud(&self, t: &Thresholds) -> bool {
        match self {
            ScreenData::LateOrders(m) => t.late_orders.is_some_and(|max| m.late > max),
            ScreenData::Response(m) => match (m.median_first_reply_secs, t.first_reply_minutes) {
                (Some(secs), Some(max)) => secs > max as i64 * 60,
                _ => false,
            },
            ScreenData::WhereIsIt(m) => t.wismo_today.is_some_and(|max| m.today > max),
            ScreenData::Refunds(m) => match (m.rate_percent(), t.refund_rate_percent) {
                (Some(rate), Some(max)) => rate > max,
                _ => false,
            },
            ScreenData::Satisfaction(m) => match (m.average(), t.rating_below) {
                (Some(average), Some(min)) => average < min,
                _ => false,
            },
            ScreenData::AdReturn(m) => {
                t.ad_return_below_target && m.ratio().is_some_and(|r| r < m.target)
            }
            _ => false,
        }
    }
}

/// When a screen turns loud. `None` switches a threshold off.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Thresholds {
    /// More late orders than this.
    pub late_orders: Option<u32>,
    /// A median first reply slower than this many minutes.
    pub first_reply_minutes: Option<u32>,
    /// More "where is my order?" tickets today than this.
    pub wismo_today: Option<u32>,
    /// A refund rate above this, in percent.
    pub refund_rate_percent: Option<f64>,
    /// A support rating below this, out of 5.
    pub rating_below: Option<f64>,
    /// Ad return under the shop's target.
    pub ad_return_below_target: bool,
}

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            late_orders: Some(10),
            first_reply_minutes: Some(120),
            wismo_today: None,
            refund_rate_percent: None,
            rating_below: None,
            ad_return_below_target: true,
        }
    }
}

impl Thresholds {
    /// Nothing is ever loud. Used to compare with the designs.
    pub fn none() -> Self {
        Self {
            late_orders: None,
            first_reply_minutes: None,
            wismo_today: None,
            refund_rate_percent: None,
            rating_below: None,
            ad_return_below_target: false,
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
        assert_eq!(ScreenKind::from_key("running_low"), None);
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
    fn pilot_order_leads_with_the_three_problem_screens() {
        assert_eq!(
            &ScreenKind::PILOT_ORDER[..3],
            &[
                ScreenKind::LateOrders,
                ScreenKind::WhereIsIt,
                ScreenKind::Response
            ]
        );
        let mut sorted = ScreenKind::PILOT_ORDER.to_vec();
        sorted.sort_by_key(|k| k.number());
        assert_eq!(sorted, ScreenKind::ALL.to_vec());
    }

    #[test]
    fn the_example_late_orders_are_loud_and_response_is_not() {
        let t = Thresholds::default();
        assert!(ScreenData::example(ScreenKind::LateOrders).is_loud(&t));
        assert!(!ScreenData::example(ScreenKind::Response).is_loud(&t));
        assert!(!ScreenData::example(ScreenKind::AdReturn).is_loud(&t));
        assert!(!ScreenData::example(ScreenKind::LateOrders).is_loud(&Thresholds::none()));
    }
}
