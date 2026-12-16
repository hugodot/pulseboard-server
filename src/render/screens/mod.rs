//! One module per screen. Each takes that screen's numbers and a footer, and
//! returns a drawn canvas.

pub mod best_sellers;
pub mod customers;
pub mod late_orders;
pub mod refunds;
pub mod response;
pub mod sales_today;
pub mod satisfaction;
pub mod status;
pub mod this_week;
pub mod topics;
pub mod where_is_it;

use super::canvas::Canvas;
use super::frame::Frame;
use crate::metrics::{ScreenData, Thresholds};

// Draw any data screen. Every screen has the black header. A screen that is
// over one of the shop's `thresholds` says so in its subtitle.
pub fn render(data: &ScreenData, frame: &Frame, thresholds: &Thresholds) -> Canvas {
    let warning = data.limit_warning(thresholds);
    let over_limit = warning.as_deref();
    match data {
        ScreenData::SalesToday(m) => sales_today::render(m, frame),
        ScreenData::LateOrders(m) => late_orders::render(m, frame, over_limit),
        ScreenData::WhereIsIt(m) => where_is_it::render(m, frame, over_limit),
        ScreenData::Response(m) => response::render(m, frame, over_limit),
        ScreenData::Refunds(m) => refunds::render(m, frame, over_limit),
        ScreenData::ThisWeek(m) => this_week::render(m, frame),
        ScreenData::BestSellers(m) => best_sellers::render(m, frame),
        ScreenData::Customers(m) => customers::render(m, frame),
        ScreenData::Satisfaction(m) => satisfaction::render(m, frame, over_limit),
        ScreenData::Topics(m) => topics::render(m, frame),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::ScreenKind;

    #[test]
    fn every_example_screen_has_a_clean_layout() {
        for kind in ScreenKind::ALL {
            let data = ScreenData::example(kind);
            for thresholds in [Thresholds::default(), Thresholds::none()] {
                let canvas = render(&data, &Frame::example(), &thresholds);
                assert_eq!(canvas.layout_problems(), Vec::<String>::new(), "{kind:?}");
            }
        }
    }

    // Limits tight enough that each of the five screens that can warn does.
    fn strict() -> Thresholds {
        Thresholds {
            late_orders: Some(3),
            first_reply_minutes: Some(45),
            wismo_today: Some(5),
            refund_rate_percent: Some(2.5),
            rating_below: Some(4.8),
        }
    }

    #[test]
    fn a_screen_over_its_limit_says_so_and_still_fits() {
        for kind in ScreenKind::ALL {
            let data = ScreenData::example(kind);
            let warned = render(&data, &Frame::example(), &strict());
            assert_eq!(warned.layout_problems(), Vec::<String>::new(), "{kind:?}");
            let calm = render(&data, &Frame::example(), &Thresholds::none());
            // The warning changes the subtitle and nothing else on the screen.
            let (warned, calm) = (warned.into_screen(), calm.into_screen());
            let rows = |screen: &[u8], from: usize, to: usize| screen[from * 50..to * 50].to_vec();
            assert_eq!(warned != calm, data.is_over_limit(&strict()), "{kind:?}");
            assert_eq!(
                rows(&warned, 0, 38),
                rows(&calm, 0, 38),
                "{kind:?}: title and number"
            );
            assert_eq!(
                rows(&warned, 64, 300),
                rows(&calm, 64, 300),
                "{kind:?}: below the header"
            );
        }
    }

    #[test]
    fn a_long_store_name_fits_the_footer() {
        let frame = Frame {
            store: Some("The Extremely Long Named Outdoor Clothing Company of Vermont".into()),
            updated: "09:05".into(),
        };
        let canvas = render(
            &ScreenData::example(ScreenKind::SalesToday),
            &frame,
            &Thresholds::default(),
        );
        assert_eq!(canvas.layout_problems(), Vec::<String>::new());
    }
}
