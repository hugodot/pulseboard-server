//! Work out every warehouse screen for one shop, in one go.

use chrono::{DateTime, Utc};

use super::orders::DailyOrders;
use super::{
    BestSellers, Customers, LateOrders, Refunds, Response, SalesToday, Satisfaction, ScreenData,
    ThisWeek, TimeFrame, Topics, WhereIsIt,
};
use crate::data::warehouse::Warehouse;
use crate::db::shops::Shop;
use crate::error::Result;
use crate::settings::Settings;

pub struct Computed {
    /// The moment and time zone the numbers are for.
    pub frame: TimeFrame,
    /// The ten screens that need only the warehouse.
    pub screens: Vec<ScreenData>,
    /// Kept for the ad return screen, which also needs sales per day and the
    /// number of new customers.
    pub daily: DailyOrders,
    pub new_customers: u32,
}

/// Compute the warehouse screens as of `build_time`, the moment the
/// warehouse was last rebuilt.
pub async fn warehouse_screens(
    w: &dyn Warehouse,
    shop: &Shop,
    settings: &Settings,
    build_time: DateTime<Utc>,
) -> Result<Computed> {
    let f = TimeFrame::new(shop.timezone, build_time);
    let daily = DailyOrders::load(w, shop, &f).await?;

    let late = LateOrders::compute(w, shop, settings, &f).await?;
    let where_is_it = WhereIsIt::compute(w, shop, settings, &f, late.late).await?;
    let customers = Customers::compute(w, shop, &f).await?;
    let new_customers = customers.new_orders();

    let screens = vec![
        ScreenData::SalesToday(SalesToday::compute(w, shop, &f).await?),
        ScreenData::LateOrders(late),
        ScreenData::WhereIsIt(where_is_it),
        ScreenData::Response(Response::compute(w, shop, settings, &f).await?),
        ScreenData::Refunds(Refunds::compute(w, shop, &f, &daily).await?),
        ScreenData::ThisWeek(ThisWeek::compute(shop, &f, &daily)),
        ScreenData::BestSellers(BestSellers::compute(w, shop, &f).await?),
        ScreenData::Customers(customers),
        ScreenData::Satisfaction(Satisfaction::compute(w, shop, &f).await?),
        ScreenData::Topics(Topics::compute(w, shop, &f).await?),
    ];
    Ok(Computed {
        frame: f,
        screens,
        daily,
        new_customers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::fixture::{FixtureWarehouse, example_shop, seed};
    use crate::metrics::{AdReturn, ScreenKind};

    async fn computed(shop: &Shop, settings: &Settings) -> Computed {
        let w = FixtureWarehouse::new();
        let built = w.last_build_time(shop).await.unwrap();
        warehouse_screens(&w, shop, settings, built).await.unwrap()
    }

    /// The headline check: fixed SQL over the example warehouse gives exactly
    /// the numbers on the designs, for every warehouse screen.
    #[tokio::test]
    async fn the_example_warehouse_reproduces_every_example_screen() {
        let c = computed(&example_shop(), &Settings::default()).await;
        assert_eq!(c.screens.len(), 10);
        for screen in &c.screens {
            assert_eq!(
                screen,
                &ScreenData::example(screen.kind()),
                "{:?}",
                screen.kind()
            );
        }
    }

    #[tokio::test]
    async fn the_headline_numbers_from_the_brief() {
        let c = computed(&example_shop(), &Settings::default()).await;
        for screen in &c.screens {
            match screen {
                ScreenData::SalesToday(m) => {
                    assert_eq!(
                        (m.sales_cents, m.last_week_to_now_cents),
                        (388_000, 348_000)
                    );
                }
                ScreenData::LateOrders(m) => assert_eq!((m.late, m.waiting_to_ship), (12, 186)),
                ScreenData::WhereIsIt(m) => assert_eq!((m.today, m.late_to_ship), (14, 12)),
                _ => {}
            }
        }
    }

    #[tokio::test]
    async fn every_time_zone_sees_the_same_numbers() {
        for tz in [
            chrono_tz::Australia::Sydney,
            chrono_tz::Europe::London,
            chrono_tz::Pacific::Honolulu,
        ] {
            let mut shop = example_shop();
            shop.timezone = tz;
            let c = computed(&shop, &Settings::default()).await;
            for screen in &c.screens {
                assert_eq!(
                    screen,
                    &ScreenData::example(screen.kind()),
                    "{:?} in {tz}",
                    screen.kind()
                );
            }
            assert_eq!(c.frame.updated_label(), "14:30");
        }
    }

    #[tokio::test]
    async fn the_ad_return_example_follows_from_sales_and_spend() {
        let shop = example_shop();
        let c = computed(&shop, &Settings::default()).await;
        let spend: Vec<Option<i64>> = seed::AD_SPEND.iter().map(|d| Some(d * 100)).collect();
        let spend: [Option<i64>; 14] = spend.try_into().unwrap();
        let ad =
            AdReturn::compute(&shop, &c.frame, &c.daily, &spend, 4.0, c.new_customers).unwrap();
        assert_eq!(
            ScreenData::AdReturn(ad),
            ScreenData::example(ScreenKind::AdReturn)
        );
        assert!(
            AdReturn::compute(&shop, &c.frame, &c.daily, &[None; 14], 4.0, c.new_customers)
                .is_none()
        );
    }

    #[tokio::test]
    async fn settings_change_the_numbers() {
        let shop = example_shop();
        // A 3-day handling time: only the 5 oldest orders are late.
        let settings = Settings {
            handling_days: 3,
            ..Settings::default()
        };
        let c = computed(&shop, &settings).await;
        let ScreenData::LateOrders(late) = &c.screens[1] else {
            panic!("late orders")
        };
        assert_eq!((late.late, late.handling_days), (5, 3));
        assert_eq!(late.band_labels()[0], "3 to 4 days");
        assert_eq!(late.waiting_to_ship, 186);

        // A shop whose WISMO tickets carry another tag: only subjects match.
        let settings = Settings {
            wismo_tags: vec!["parcel-chase".into()],
            ..Settings::default()
        };
        let c = computed(&shop, &settings).await;
        let ScreenData::WhereIsIt(wismo) = &c.screens[2] else {
            panic!("where is it")
        };
        assert!(wismo.today < 14 && wismo.today > 0, "{}", wismo.today);
    }
}
