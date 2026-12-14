//! One module per screen. Each takes that screen's numbers and a footer, and
//! returns a drawn canvas.

pub mod ad_return;
pub mod best_sellers;
pub mod conversion;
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

/// Draw any data screen. `thresholds` decides whether it gets the loud header.
pub fn render(data: &ScreenData, frame: &Frame, thresholds: &Thresholds) -> Canvas {
    let loud = data.is_loud(thresholds);
    match data {
        ScreenData::SalesToday(m) => sales_today::render(m, frame),
        ScreenData::LateOrders(m) => late_orders::render(m, frame, loud),
        ScreenData::WhereIsIt(m) => where_is_it::render(m, frame, loud),
        ScreenData::Response(m) => response::render(m, frame, loud),
        ScreenData::Refunds(m) => refunds::render(m, frame, loud),
        ScreenData::ThisWeek(m) => this_week::render(m, frame),
        ScreenData::BestSellers(m) => best_sellers::render(m, frame),
        ScreenData::Customers(m) => customers::render(m, frame),
        ScreenData::Satisfaction(m) => satisfaction::render(m, frame, loud),
        ScreenData::Topics(m) => topics::render(m, frame),
        ScreenData::AdReturn(m) => ad_return::render(m, frame, loud),
        ScreenData::Conversion(m) => conversion::render(m, frame),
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
