//! Builds the example store's data.
//!
//! The example store is a clothing shop seen on Wednesday 9 December 2026 at
//! 14:30, its local time. The rows are generated, not typed in, but nothing
//! is random: every count and total below is chosen so that the twelve
//! screens show the numbers in `metrics::*::example()`, and so that the
//! numbers agree with each other (the 12 late orders on screen 2 are the 12
//! on screen 3; the week's sales on screen 6 are the sales behind the ad
//! return on screen 11).
//!
//! Days are counted from today: 0 is Wed 9 Dec, -1 is Tue 8 Dec, -7 is the
//! Wednesday before, -14 the one before that.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use chrono_tz::Tz;
use sqlx::SqlitePool;

use crate::db::ts;
use crate::error::Result;
use crate::metrics::time::local_to_utc;

/// Every row carries the shop's connection id, as the real warehouse does.
pub const CONNECTION: &str = "example-connection";

/// Today in the example: Wednesday 9 December 2026.
pub fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 9).expect("valid date")
}

/// "Now" in the example: 14:30, in minutes after midnight.
pub const NOW_MIN: i64 = 14 * 60 + 30;

/// The example's "now" for a shop in `tz`.
pub fn now(tz: Tz) -> DateTime<Utc> {
    at(tz, 0, NOW_MIN * 60)
}

/// A local time as UTC: `day` days from today, `secs` after local midnight.
/// `secs` may run past midnight.
fn at(tz: Tz, day: i64, secs: i64) -> DateTime<Utc> {
    let midnight = (today() + Duration::days(day))
        .and_hms_opt(0, 0, 0)
        .expect("midnight");
    local_to_utc(tz, midnight) + Duration::seconds(secs)
}

// ---- The example store's numbers -------------------------------------------

/// Orders, sales (dollars) and returning-customer orders per day.
/// Index 0 is day -14, index 13 is day -1.
const ORDERS: [i64; 14] = [84, 78, 112, 81, 74, 87, 74, 88, 70, 72, 48, 44, 150, 140];
const SALES: [i64; 14] = [
    6620, 6180, 8940, 6410, 5820, 6890, 5490, 6960, 5530, 5690, 3790, 3480, 12000, 11470,
];
const RETURNING: [i64; 14] = [29, 27, 39, 28, 26, 31, 27, 33, 27, 28, 19, 17, 56, 53];
/// Sales from returning customers over days -7..-1, in cents: 233 orders at
/// an average of $91. New customers make up the rest of the week's $48,920.
const RETURNING_SALES_CENTS: i64 = 2_123_000;

/// Last Wednesday by hour bucket: `(from minute, to minute, orders, dollars)`.
/// The 14:00 hour is split at 14:30 so "to the same time" is exact: 44
/// orders and $3,480 before it, 88 and $6,960 for the day.
const LAST_WEDNESDAY: [(i64, i64, i64, i64); 25] = [
    (0, 60, 2, 180),
    (60, 120, 1, 60),
    (120, 180, 1, 60),
    (180, 240, 1, 20),
    (240, 300, 1, 40),
    (300, 360, 1, 60),
    (360, 420, 2, 120),
    (420, 480, 2, 180),
    (480, 540, 4, 360),
    (540, 600, 5, 360),
    (600, 660, 6, 480),
    (660, 720, 6, 480),
    (720, 780, 6, 480),
    (780, 840, 4, 420),
    (840, 870, 2, 180),
    (870, 900, 3, 260),
    (900, 960, 5, 410),
    (960, 1020, 6, 430),
    (1020, 1080, 5, 370),
    (1080, 1140, 5, 380),
    (1140, 1200, 5, 420),
    (1200, 1260, 6, 470),
    (1260, 1320, 5, 370),
    (1320, 1380, 3, 230),
    (1380, 1440, 1, 140),
];

/// Today so far: 49 orders, $3,880 by 14:30.
const TODAY: [(i64, i64, i64, i64); 15] = [
    (0, 60, 2, 200),
    (60, 120, 1, 70),
    (120, 180, 1, 65),
    (180, 240, 1, 25),
    (240, 300, 1, 40),
    (300, 360, 1, 70),
    (360, 420, 2, 130),
    (420, 480, 3, 200),
    (480, 540, 5, 400),
    (540, 600, 5, 400),
    (600, 660, 7, 540),
    (660, 720, 7, 540),
    (720, 780, 6, 530),
    (780, 840, 5, 470),
    (840, 870, 2, 200),
];

pub const PRODUCTS: [&str; 17] = [
    "Merino Crew",
    "Linen Shirt",
    "Field Jacket",
    "Wool Socks",
    "Canvas Cap",
    "Trail Shorts",
    "Rib Beanie",
    "Chore Coat",
    "Henley Tee",
    "Camp Mug",
    "Wax Tin",
    "Tote Bag",
    "Flannel Shirt",
    "Boot Laces",
    "Rain Shell",
    "Card Wallet",
    "Wool Scarf",
];
/// Units sold per product over days -7..-1, and over days -14..-8.
const UNITS_THIS_WEEK: [i64; 17] = [
    96, 71, 64, 58, 44, 40, 38, 36, 34, 32, 30, 28, 26, 24, 22, 20, 18,
];
const UNITS_LAST_WEEK: [i64; 17] = [
    88, 62, 82, 36, 38, 38, 36, 35, 33, 30, 29, 27, 25, 23, 21, 19, 17,
];

/// Refunds made over days -7..-1: `(product, orders)`. 42 orders, $2,184.
const REFUNDED_THIS_WEEK: [(usize, i64); 10] = [
    (2, 9),
    (1, 7),
    (0, 6),
    (3, 5),
    (4, 4),
    (5, 3),
    (6, 3),
    (7, 2),
    (8, 2),
    (9, 1),
];
const REFUNDED_CENTS: i64 = 218_400;
const FULL_REFUNDS: i64 = 17;

/// Tickets per day, days -14..-1, and how many of them ask where an order is.
const TICKETS: [i64; 14] = [39, 38, 40, 41, 37, 38, 37, 40, 38, 41, 43, 39, 41, 39];
const WISMO: [i64; 14] = [10, 9, 11, 12, 10, 9, 10, 11, 10, 13, 16, 14, 12, 11];

/// Tags on the other tickets over days -7..-1. `""` is an untagged ticket.
const OTHER_TAGS: [(&str, i64); 9] = [
    ("returns", 46),
    ("sizing", 38),
    ("product-question", 31),
    ("refund", 24),
    ("damaged-item", 17),
    ("discount-code", 12),
    ("late-delivery", 9),
    ("wholesale", 5),
    ("", 12),
];

/// Ad spend per day in dollars, days -14..-1, across both networks.
pub const AD_SPEND: [i64; 14] = [
    1470, 1380, 1990, 1420, 1290, 1530, 1220, 1590, 1420, 1480, 1010, 950, 2650, 2550,
];

// ---- Small deterministic helpers -------------------------------------------

/// Split `total` into `n` positive, uneven parts that sum to it exactly.
/// Parts are whole multiples of 5 except the last, which takes the remainder.
fn split(total: i64, n: i64, salt: i64) -> Vec<i64> {
    if n <= 0 {
        return Vec::new();
    }
    let weights: Vec<i64> = (0..n)
        .map(|i| 60 + (i * 37 + salt * 11).rem_euclid(80))
        .collect();
    let sum: i64 = weights.iter().sum();
    let mut parts: Vec<i64> = weights.iter().map(|w| (total * w / sum) / 5 * 5).collect();
    let used: i64 = parts.iter().take(n as usize - 1).sum();
    parts[n as usize - 1] = total - used;
    assert!(
        parts.iter().all(|p| *p > 0),
        "split({total}, {n}) left a part empty"
    );
    parts
}

/// `k` of `n` positions, spread evenly.
fn spread_flags(n: i64, k: i64) -> Vec<bool> {
    (0..n)
        .map(|i| (i + 1) * k / n.max(1) > i * k / n.max(1))
        .collect()
}

/// How busy each hour is, for orders and for tickets.
const ORDER_HOURS: [i64; 24] = [
    2, 2, 1, 1, 1, 2, 4, 6, 10, 12, 14, 14, 14, 12, 12, 10, 10, 10, 10, 12, 12, 10, 6, 4,
];
const TICKET_HOURS: [i64; 24] = [
    1, 1, 1, 1, 1, 1, 2, 6, 8, 10, 12, 12, 12, 12, 12, 10, 10, 8, 8, 8, 6, 4, 2, 2,
];

/// `n` times of day (seconds) between two minutes, following an hourly
/// profile, in order.
fn times(n: i64, from_min: i64, to_min: i64, profile: &[i64; 24]) -> Vec<i64> {
    let weight = |minute: i64| profile[(minute / 60).clamp(0, 23) as usize];
    let total: i64 = (from_min..to_min).map(weight).sum();
    let mut out = Vec::with_capacity(n as usize);
    let (mut minute, mut seen) = (from_min, 0i64);
    for i in 0..n {
        // The i-th time sits at the (i + 0.5) / n point of the day's weight.
        let target = total * (2 * i + 1) / (2 * n);
        while minute < to_min - 1 && seen + weight(minute) <= target {
            seen += weight(minute);
            minute += 1;
        }
        out.push(minute * 60 + (i * 23) % 60);
    }
    out
}

/// `n` times spaced evenly between two minutes.
fn even_times(n: i64, from_min: i64, to_min: i64) -> Vec<i64> {
    (0..n)
        .map(|i| from_min * 60 + (to_min - from_min) * 60 * (2 * i + 1) / (2 * n))
        .collect()
}

// ---- Orders -----------------------------------------------------------------

struct Order {
    day: i64,
    secs: i64,
    cents: i64,
    returning: bool,
    status: &'static str,
    paid: bool,
    /// `(day, secs)` it shipped, if it has.
    fulfilled: Option<(i64, i64)>,
    /// Product index of each line item, one unit each.
    items: Vec<usize>,
    /// Units refunded per line item.
    refunded: Vec<i64>,
}

fn order(day: i64, secs: i64, cents: i64, returning: bool) -> Order {
    Order {
        day,
        secs,
        cents,
        returning,
        status: "paid",
        paid: true,
        fulfilled: None,
        items: Vec::new(),
        refunded: Vec::new(),
    }
}

/// A day with an hour-by-hour plan.
fn bucket_day(day: i64, buckets: &[(i64, i64, i64, i64)], returning: i64) -> Vec<Order> {
    let mut out = Vec::new();
    for (b, &(from, to, n, dollars)) in buckets.iter().enumerate() {
        let amounts = split(dollars * 100, n, day + b as i64);
        for (secs, cents) in even_times(n, from, to).into_iter().zip(amounts) {
            out.push(order(day, secs, cents, false));
        }
    }
    let total = out.len() as i64;
    for (o, flag) in out.iter_mut().zip(spread_flags(total, returning)) {
        o.returning = flag;
    }
    out
}

/// A day given only its totals. `before_cut` puts that many orders before
/// 14:30 and the rest after.
fn plain_day(
    day: i64,
    n: i64,
    cents: i64,
    returning: i64,
    returning_cents: i64,
    before_cut: Option<i64>,
) -> Vec<Order> {
    let secs = match before_cut {
        Some(before) => {
            let mut t = times(before, 0, NOW_MIN, &ORDER_HOURS);
            t.extend(times(n - before, NOW_MIN, 1440, &ORDER_HOURS));
            t
        }
        None => times(n, 0, 1440, &ORDER_HOURS),
    };
    let flags = spread_flags(n, returning);
    let mut from_returning = split(returning_cents, returning, day).into_iter();
    let mut from_new = split(cents - returning_cents, n - returning, day + 3).into_iter();
    secs.into_iter()
        .zip(flags)
        .map(|(s, flag)| {
            let amount = if flag {
                from_returning.next()
            } else {
                from_new.next()
            };
            order(day, s, amount.expect("as many amounts as orders"), flag)
        })
        .collect()
}

/// A list of product indices holding `units[i]` of product `i`, mixed so
/// that every product is spread across the list.
fn mixed_products(units: &[i64; 17]) -> Vec<usize> {
    let total: i64 = units.iter().sum();
    let mut left = *units;
    let mut out = Vec::with_capacity(total as usize);
    for _ in 0..total {
        // Take the product that is furthest behind its share.
        let next = (0..17)
            .filter(|&i| left[i] > 0)
            .max_by_key(|&i| (left[i] * 1000 / units[i], std::cmp::Reverse(i)))
            .expect("units left");
        left[next] -= 1;
        out.push(next);
    }
    out
}

fn give_items(orders: &mut [&mut Order], units: &[i64; 17]) {
    let list = mixed_products(units);
    let n = orders.len();
    assert!(list.len() >= n, "fewer units than orders");
    for (o, product) in orders.iter_mut().zip(&list) {
        o.items.push(*product);
    }
    // The units beyond one per order become second items, on every other
    // order from the end, so plenty of single-item orders remain.
    for (j, product) in list[n..].iter().enumerate() {
        orders[n - 1 - (j * 2) % n].items.push(*product);
    }
}

fn build_orders() -> Vec<Order> {
    let mut orders: Vec<Order> = Vec::new();

    // Last Wednesday and today follow an hourly plan.
    let last_wednesday = bucket_day(-7, &LAST_WEDNESDAY, RETURNING[7]);
    let wednesday_returning: i64 = last_wednesday
        .iter()
        .filter(|o| o.returning)
        .map(|o| o.cents)
        .sum();
    orders.extend(last_wednesday);
    orders.extend(bucket_day(0, &TODAY, 19));

    // The other days of the week share out what is left of the returning
    // customers' sales, in proportion to their returning orders.
    let rest_cents = RETURNING_SALES_CENTS - wednesday_returning;
    let rest_orders: i64 = RETURNING[8..14].iter().sum();
    let mut given = 0;
    for i in 0..14usize {
        let day = i as i64 - 14;
        if day == -7 {
            continue;
        }
        let returning_cents = if day < -7 {
            // The week before is not shown split this way. Any fair split.
            SALES[i] * 100 * RETURNING[i] * 115 / (ORDERS[i] * 100)
        } else if day == -1 {
            rest_cents - given
        } else {
            let share = (rest_cents * RETURNING[i] / rest_orders) / 5 * 5;
            given += share;
            share
        };
        // Monday: 82 orders before 14:30 and 68 after, for the late-order counts.
        let before_cut = (day == -2).then_some(82);
        orders.extend(plain_day(
            day,
            ORDERS[i],
            SALES[i] * 100,
            RETURNING[i],
            returning_cents,
            before_cut,
        ));
    }
    orders.sort_by_key(|o| (o.day, o.secs));

    // What each order holds.
    give_items(
        &mut orders
            .iter_mut()
            .filter(|o| (-14..-7).contains(&o.day))
            .collect::<Vec<_>>(),
        &UNITS_LAST_WEEK,
    );
    give_items(
        &mut orders
            .iter_mut()
            .filter(|o| (-7..0).contains(&o.day))
            .collect::<Vec<_>>(),
        &UNITS_THIS_WEEK,
    );
    for (i, o) in orders.iter_mut().filter(|o| o.day == 0).enumerate() {
        o.items.push(i % 17);
    }
    for o in orders.iter_mut() {
        o.refunded = vec![0; o.items.len()];
    }

    ship(&mut orders);
    orders
}

/// Decide which orders have shipped, and when. This is what screen 2 counts.
fn ship(orders: &mut [Order]) {
    // By default an order ships the next morning.
    for (i, o) in orders.iter_mut().enumerate() {
        o.fulfilled = Some((o.day + 1, 9 * 3600 + (i as i64 % 20) * 600));
    }
    let nearest = |orders: &[Order], day: i64, minute: i64| -> usize {
        (0..orders.len())
            .filter(|&i| orders[i].day == day)
            .min_by_key(|&i| (orders[i].secs - minute * 60).abs())
            .expect("orders on that day")
    };

    // Five old orders still waiting: 3 to 5 days old, and over 5.
    for (day, minute) in [(-3, 600), (-4, 960), (-4, 540), (-5, 660), (-6, 550)] {
        let i = nearest(orders, day, minute);
        orders[i].fulfilled = None;
    }
    // Two more were late at midnight and went out this morning.
    for (n, (day, minute)) in [(-3, 900), (-4, 720)].into_iter().enumerate() {
        let i = nearest(orders, day, minute);
        orders[i].fulfilled = Some((0, 9 * 3600 + n as i64 * 1800));
    }

    // Monday: 7 of the morning's orders and 23 of the afternoon's are still
    // waiting. Of the 120 that shipped, 25 went on Tuesday and 95 today.
    let monday: Vec<usize> = (0..orders.len()).filter(|&i| orders[i].day == -2).collect();
    let (morning, afternoon): (Vec<usize>, Vec<usize>) = monday
        .iter()
        .copied()
        .partition(|&i| orders[i].secs < NOW_MIN * 60);
    let mut shipped = Vec::new();
    for (group, waiting) in [(&morning, 7), (&afternoon, 23)] {
        for (&i, waits) in group.iter().zip(spread_flags(group.len() as i64, waiting)) {
            if waits {
                orders[i].fulfilled = None;
            } else {
                shipped.push(i);
            }
        }
    }
    for (n, &i) in shipped.iter().enumerate() {
        orders[i].fulfilled = Some(if n < 25 {
            (-1, 15 * 3600 + n as i64 * 300)
        } else {
            (0, 8 * 3600 + (n as i64 - 25) * 220)
        });
    }

    // Tuesday: 106 still waiting, 4 shipped the same day, 30 today.
    let tuesday: Vec<usize> = (0..orders.len()).filter(|&i| orders[i].day == -1).collect();
    let mut n = 0;
    for (&i, waits) in tuesday.iter().zip(spread_flags(tuesday.len() as i64, 106)) {
        if waits {
            orders[i].fulfilled = None;
        } else {
            orders[i].fulfilled = Some(if n < 4 {
                (-1, 20 * 3600 + n * 900)
            } else {
                (0, 10 * 3600 + (n - 4) * 400)
            });
            n += 1;
        }
    }

    // Today: the first 4 orders have already gone out.
    for (n, o) in orders.iter_mut().filter(|o| o.day == 0).enumerate() {
        o.fulfilled = (n < 4).then_some((0, 13 * 3600 + n as i64 * 900));
    }
}

struct Refund {
    order: usize,
    day: i64,
    secs: i64,
    cents: i64,
    full: bool,
}

/// Pick the orders that were refunded and mark their line items.
fn build_refunds(orders: &mut [Order]) -> Vec<Refund> {
    let mut refunds = Vec::new();

    // This week's refunds are on single-item orders from days -13..-8, chosen
    // by product so the "most refunded" list comes out as planned.
    let mut picks: Vec<usize> = Vec::new();
    for (product, count) in REFUNDED_THIS_WEEK {
        let found: Vec<usize> = (0..orders.len())
            .filter(|&i| {
                (-13..-7).contains(&orders[i].day)
                    && orders[i].items == [product]
                    && !picks.contains(&i)
            })
            .take(count as usize)
            .collect();
        assert_eq!(
            found.len() as i64,
            count,
            "not enough single-item orders of {}",
            PRODUCTS[product]
        );
        picks.extend(found);
    }
    picks.sort();
    let full = spread_flags(picks.len() as i64, FULL_REFUNDS);
    let full_cents: i64 = picks
        .iter()
        .zip(&full)
        .filter(|(_, f)| **f)
        .map(|(&i, _)| orders[i].cents)
        .sum();
    let partial_orders_cents: i64 = picks
        .iter()
        .zip(&full)
        .filter(|(_, f)| !**f)
        .map(|(&i, _)| orders[i].cents)
        .sum();
    let partial_cents = REFUNDED_CENTS - full_cents;
    assert!(
        partial_cents > 0 && partial_cents < partial_orders_cents,
        "refund plan does not add up"
    );
    let last_partial = picks
        .iter()
        .zip(&full)
        .rposition(|(_, f)| !*f)
        .expect("a partial refund");
    let mut given = 0;
    for (n, (&i, &is_full)) in picks.iter().zip(&full).enumerate() {
        let cents = if is_full {
            orders[i].cents
        } else if n == last_partial {
            partial_cents - given
        } else {
            // Each partial refund is the same share of its order.
            let part = orders[i].cents * partial_cents / partial_orders_cents;
            given += part;
            part
        };
        orders[i].status = if is_full {
            "refunded"
        } else {
            "partially_refunded"
        };
        orders[i].refunded = vec![1];
        refunds.push(Refund {
            order: i,
            day: -7 + n as i64 * 7 / picks.len() as i64,
            secs: 10 * 3600 + (n as i64 % 6) * 2400,
            cents,
            full: is_full,
        });
    }

    // The week before: 43 refunded orders, all bought on day -14.
    let earlier: Vec<usize> = (0..orders.len())
        .filter(|&i| orders[i].day == -14 && orders[i].items.len() == 1)
        .take(43)
        .collect();
    assert_eq!(earlier.len(), 43);
    for (n, (&i, is_full)) in earlier.iter().zip(spread_flags(43, 14)).enumerate() {
        orders[i].status = if is_full {
            "refunded"
        } else {
            "partially_refunded"
        };
        orders[i].refunded = vec![1];
        refunds.push(Refund {
            order: i,
            day: -13 + n as i64 * 6 / 43,
            secs: 11 * 3600 + (n as i64 % 5) * 1800,
            cents: if is_full {
                orders[i].cents
            } else {
                orders[i].cents * 2 / 5
            },
            full: is_full,
        });
    }
    refunds
}

// ---- Tickets ----------------------------------------------------------------

struct Ticket {
    day: i64,
    secs: i64,
    subject: String,
    tag: &'static str,
    /// Seconds to the first reply. `None` = not answered yet.
    first_reply: Option<i64>,
    open: bool,
    spam: bool,
    trashed: bool,
    snoozed: bool,
    /// When the customer last wrote, if later than the first message.
    wrote_again: Option<i64>,
    /// `(score, scored)` of a satisfaction survey: score `None` = not answered.
    survey: Option<Option<i64>>,
}

fn ticket(
    day: i64,
    secs: i64,
    tag: &'static str,
    subject: &str,
    first_reply: Option<i64>,
) -> Ticket {
    Ticket {
        day,
        secs,
        subject: subject.to_string(),
        tag,
        first_reply,
        open: first_reply.is_none(),
        spam: false,
        trashed: false,
        snoozed: false,
        wrote_again: None,
        survey: None,
    }
}

fn subject_for(tag: &str, i: i64) -> &'static str {
    match tag {
        "order-status" => [
            "Where is my order?",
            "Order status",
            "Has my order shipped?",
            "Tracking number",
        ][i as usize % 4],
        "returns" => "Return request",
        "sizing" => "Sizing question",
        "product-question" => "Question about the fabric",
        "refund" => "Refund request",
        "damaged-item" => "Item arrived damaged",
        "discount-code" => "Discount code not working",
        "late-delivery" => "Delivery took too long",
        "wholesale" => "Wholesale enquiry",
        _ => "General question",
    }
}

/// A "where is my order?" subject on a ticket with no tag: found by its words.
const UNTAGGED_WISMO: [&str; 3] = [
    "Where is my order?",
    "Tracking not updating",
    "Package hasn't arrived",
];

/// The latest an ordinary ticket is created, and the latest it is answered:
/// both before midnight, so an old ticket's reply can never fall into
/// yesterday's or today's replies.
const LAST_TICKET_SECS: i64 = 86_000;
const LAST_REPLY_SECS: i64 = 86_340;

/// Seconds to a first reply for an ordinary ticket created at `secs`.
fn ordinary_reply(secs: i64, i: i64) -> i64 {
    [600, 1500, 2400, 3300, 4800, 6600][i as usize % 6].min(LAST_REPLY_SECS - secs)
}

fn build_tickets() -> Vec<Ticket> {
    let mut tickets = Vec::new();
    let mut other_tags: Vec<&'static str> = Vec::new();
    {
        // The week's other tags, mixed the same way the products are.
        let total: i64 = OTHER_TAGS.iter().map(|t| t.1).sum();
        let mut left: Vec<i64> = OTHER_TAGS.iter().map(|t| t.1).collect();
        for _ in 0..total {
            let next = (0..left.len())
                .filter(|&i| left[i] > 0)
                .max_by_key(|&i| (left[i] * 1000 / OTHER_TAGS[i].1, std::cmp::Reverse(i)))
                .expect("tags left");
            left[next] -= 1;
            other_tags.push(OTHER_TAGS[next].0);
        }
    }
    let mut other_tags = other_tags.into_iter();

    for i in 0..14usize {
        let day = i as i64 - 14;
        let (all, wismo) = (TICKETS[i], WISMO[i]);
        if day == -1 {
            continue; // Yesterday has its own plan below.
        }
        // Where-is-my-order tickets. Last Wednesday: 9 before 14:30, 2 after.
        let wismo_times = if day == -7 {
            let mut t = times(9, 0, NOW_MIN, &TICKET_HOURS);
            t.extend(times(2, NOW_MIN, 1440, &TICKET_HOURS));
            t
        } else {
            times(wismo, 0, 1440, &TICKET_HOURS)
        };
        for (n, secs) in wismo_times.into_iter().enumerate() {
            let (n, secs) = (n as i64, secs.min(LAST_TICKET_SECS));
            // One a day carries no tag and is found by its subject.
            let t = if n == 1 {
                ticket(
                    day,
                    secs,
                    "",
                    UNTAGGED_WISMO[i % 3],
                    Some(ordinary_reply(secs, n)),
                )
            } else {
                ticket(
                    day,
                    secs,
                    "order-status",
                    subject_for("order-status", n),
                    Some(ordinary_reply(secs, n)),
                )
            };
            tickets.push(t);
        }
        for (n, secs) in times(all - wismo, 0, 1440, &TICKET_HOURS)
            .into_iter()
            .enumerate()
        {
            let n = n as i64;
            let tag = if day < -7 {
                [
                    "returns",
                    "sizing",
                    "product-question",
                    "refund",
                    "damaged-item",
                    "discount-code",
                ][n as usize % 6]
            } else {
                other_tags.next().expect("a tag for every ticket")
            };
            // Offset by 30 s so no two tickets share a moment.
            let secs = (secs + 30).min(LAST_TICKET_SECS);
            tickets.push(ticket(
                day,
                secs,
                tag,
                subject_for(tag, n),
                Some(ordinary_reply(secs, n + 3)),
            ));
        }
    }

    // Yesterday: 20 tickets answered the same day (median 1h 12m), and 19
    // that came in after 16:00 and were answered this morning.
    const YESTERDAY_REPLIES: [i64; 20] = [
        600, 1200, 1800, 2400, 2700, 3000, 3300, 3600, 3900, 4200, 4440, 4800, 5400, 6000, 6600,
        7200, 7800, 8400, 9000, 9600,
    ];
    let mut yesterday = Vec::new();
    for (n, secs) in even_times(20, 7 * 60, 15 * 60).into_iter().enumerate() {
        // Shuffle the reply times across the day.
        yesterday.push((secs, YESTERDAY_REPLIES[(n * 7) % 20]));
    }
    for (n, secs) in even_times(19, 16 * 60, 23 * 60 + 30)
        .into_iter()
        .enumerate()
    {
        yesterday.push((secs, 86_400 - secs + 7 * 3600 + n as i64 * 540));
    }
    let wismo_flags = spread_flags(39, WISMO[13]);
    let mut untagged_done = false;
    for (n, ((secs, reply), is_wismo)) in yesterday.into_iter().zip(wismo_flags).enumerate() {
        let n = n as i64;
        let t = if is_wismo && !untagged_done {
            untagged_done = true;
            ticket(-1, secs, "", UNTAGGED_WISMO[1], Some(reply))
        } else if is_wismo {
            ticket(
                -1,
                secs,
                "order-status",
                subject_for("order-status", n),
                Some(reply),
            )
        } else {
            let tag = other_tags.next().expect("a tag for every ticket");
            ticket(-1, secs, tag, subject_for(tag, n), Some(reply))
        };
        tickets.push(t);
    }
    assert!(other_tags.next().is_none(), "tags left over");

    // Today: 45 tickets so far. 26 answered within the hour, 9 answered
    // later, 10 not answered yet (3 of those under an hour old).
    const SLOW_REPLIES: [i64; 9] = [3780, 3900, 4200, 4500, 5000, 5400, 6000, 6600, 7200];
    const UNANSWERED_MIN: [i64; 10] = [820, 835, 850, 640, 680, 720, 760, 800, 430, 570];
    let mut today: Vec<(i64, Option<i64>)> = Vec::new();
    for (n, secs) in even_times(26, 10, 13 * 60 + 20).into_iter().enumerate() {
        today.push((secs, Some(240 + n as i64 * 125)));
    }
    for (n, secs) in even_times(9, 7 * 60, 11 * 60 + 30).into_iter().enumerate() {
        today.push((secs + 15, Some(SLOW_REPLIES[n])));
    }
    for minute in UNANSWERED_MIN {
        today.push((minute * 60, None));
    }
    // 14 ask where an order is: 10 of the quick ones, and unanswered 0, 3, 5, 8.
    let quick_wismo = spread_flags(26, 10);
    let other_today = [
        "returns",
        "sizing",
        "product-question",
        "refund",
        "damaged-item",
        "discount-code",
        "",
    ];
    for (n, (secs, reply)) in today.into_iter().enumerate() {
        let is_wismo = if n < 26 {
            quick_wismo[n]
        } else {
            n >= 35 && [0, 3, 5, 8].contains(&(n - 35))
        };
        let n = n as i64;
        let t = if is_wismo && n == 2 {
            ticket(0, secs, "", UNTAGGED_WISMO[0], reply)
        } else if is_wismo {
            ticket(
                0,
                secs,
                "order-status",
                subject_for("order-status", n),
                reply,
            )
        } else {
            let tag = other_today[n as usize % other_today.len()];
            ticket(0, secs, tag, subject_for(tag, n), reply)
        };
        tickets.push(t);
    }

    reopen(&mut tickets);
    surveys(&mut tickets);

    // Noise the metrics must ignore: spam and trashed tickets that look like
    // "where is my order?" tickets.
    for n in 0..5i64 {
        let mut t = ticket(
            -5 + n,
            12 * 3600 + n * 100,
            "order-status",
            "Where is my order?",
            Some(900),
        );
        t.spam = n < 3;
        t.trashed = n >= 3;
        tickets.push(t);
    }
    tickets
}

/// Older tickets where the customer has written back and is waiting again.
/// With today's 10 unanswered tickets they make the 38 on screen 4.
fn reopen(tickets: &mut [Ticket]) {
    let closed = |t: &Ticket, tag: &str| (-5..-1).contains(&t.day) && !t.open && t.tag == tag;
    let take = |tickets: &mut [Ticket], tag: &str, minute: i64| -> usize {
        let i = tickets
            .iter()
            .position(|t| closed(t, tag))
            .expect("a ticket to reopen");
        tickets[i].open = true;
        tickets[i].wrote_again = Some(minute * 60);
        i
    };

    // Waiting over 8 hours: the oldest wrote at 03:10, 11h 20m ago.
    let oldest = take(tickets, "refund", 190);
    tickets[oldest].subject = "Refund not received".into();
    take(tickets, "returns", 270);
    take(tickets, "sizing", 330);
    // 4 to 8 hours.
    for minute in [400, 470, 520, 590] {
        take(tickets, "returns", minute);
    }
    // 1 to 4 hours.
    for minute in [645, 675, 710, 740, 765, 785, 805] {
        take(tickets, "product-question", minute);
    }
    // Under an hour: 14, of which 5 ask where an order is.
    for n in 0..14i64 {
        take(
            tickets,
            if n < 5 { "order-status" } else { "sizing" },
            812 + n * 4,
        );
    }
    // Two more wrote back but are snoozed until tomorrow: not waiting.
    for minute in [700, 720] {
        let i = take(tickets, "damaged-item", minute);
        tickets[i].snoozed = true;
    }
}

/// Satisfaction surveys: 52 answered over days -7..-1 averaging 4.6, and 48
/// the week before averaging 4.5. A survey is answered a day after its ticket.
fn surveys(tickets: &mut [Ticket]) {
    let give = |tickets: &mut [Ticket],
                days: std::ops::Range<i64>,
                tag: Option<&str>,
                score: Option<i64>| {
        let i = tickets
            .iter()
            .position(|t| {
                days.contains(&t.day)
                    && !t.open
                    && t.survey.is_none()
                    && tag.is_none_or(|want| t.tag == want)
            })
            .expect("a ticket to survey");
        tickets[i].survey = Some(score);
    };
    // The four low ratings: three on late deliveries, one on a damaged item.
    for score in [1, 2, 1] {
        give(tickets, -8..-2, Some("late-delivery"), Some(score));
    }
    give(tickets, -8..-2, Some("damaged-item"), Some(2));
    give(tickets, -8..-2, Some("returns"), Some(3));
    for _ in 0..5 {
        give(tickets, -8..-2, Some("sizing"), Some(4));
    }
    for n in 0..42 {
        give(
            tickets,
            -8..-2,
            Some(["order-status", "returns", "product-question"][n % 3]),
            Some(5),
        );
    }
    for _ in 0..6 {
        give(tickets, -8..-2, Some("refund"), None);
    }
    for n in 0..48 {
        let score = if n < 30 {
            5
        } else if n < 42 {
            4
        } else {
            3
        };
        give(tickets, -14..-9, None, Some(score));
    }
}

// ---- Writing the tables -----------------------------------------------------

const SCHEMA: &str = "
CREATE TABLE shopify_fact_orders (
    source_connection_id TEXT, order_id INTEGER, name TEXT, customer_id INTEGER,
    processed_at TEXT, total_price REAL, financial_status TEXT,
    is_paid INTEGER, is_fulfilled INTEGER, fulfilled_at TEXT);
CREATE TABLE shopify_fact_order_line_items (
    source_connection_id TEXT, line_item_id INTEGER, order_id INTEGER, product_id INTEGER,
    name TEXT, variant_title TEXT, sku TEXT, quantity INTEGER, price REAL, refunded_quantity INTEGER);
CREATE TABLE shopify_fact_refunds (
    source_connection_id TEXT, refund_id INTEGER, order_id INTEGER,
    created_at TEXT, amount REAL, is_full_refund INTEGER);
CREATE TABLE shopify_dim_products (source_connection_id TEXT, product_id INTEGER, title TEXT);
CREATE TABLE shopify_dim_customers (source_connection_id TEXT, customer_id INTEGER, orders_count INTEGER);
CREATE TABLE gorgias_fact_tickets (
    source_connection_id TEXT, ticket_id INTEGER, subject TEXT, status TEXT, spam INTEGER,
    trashed_at TEXT, snooze_at TEXT, created_at TEXT,
    first_response_time_seconds INTEGER, last_received_message_at TEXT);
CREATE TABLE gorgias_bridge_ticket_tags (source_connection_id TEXT, ticket_id INTEGER, tag_name TEXT);
CREATE TABLE gorgias_dim_tags (source_connection_id TEXT, tag_name TEXT);
CREATE TABLE gorgias_fact_messages (
    source_connection_id TEXT, message_id INTEGER, ticket_id INTEGER,
    from_agent INTEGER, is_public INTEGER, deleted_at TEXT, sent_at TEXT);
CREATE TABLE gorgias_fact_csat_surveys (
    source_connection_id TEXT, survey_id INTEGER, ticket_id INTEGER,
    score INTEGER, is_scored INTEGER, scored_at TEXT);
CREATE INDEX orders_processed ON shopify_fact_orders(processed_at);
CREATE INDEX line_items_order ON shopify_fact_order_line_items(order_id);
CREATE INDEX tickets_created ON gorgias_fact_tickets(created_at);
CREATE INDEX ticket_tags_ticket ON gorgias_bridge_ticket_tags(ticket_id);
CREATE INDEX messages_ticket ON gorgias_fact_messages(ticket_id);
";

/// A text value as SQL. The data is all our own; this only has to cope with
/// an apostrophe in a subject line.
fn q(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

fn q_opt(text: Option<String>) -> String {
    text.map(|t| q(&t)).unwrap_or_else(|| "NULL".into())
}

fn n_opt(number: Option<i64>) -> String {
    number
        .map(|n| n.to_string())
        .unwrap_or_else(|| "NULL".into())
}

fn dollars(cents: i64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

/// Create the warehouse tables in `pool` and fill them for a shop in `tz`.
pub async fn seed(pool: &SqlitePool, tz: Tz) -> Result<()> {
    sqlx::raw_sql(&script(tz)).execute(pool).await?;
    Ok(())
}

/// The whole example as one SQL script: the tables, then every row.
fn script(tz: Tz) -> String {
    use std::fmt::Write;

    let mut orders = build_orders();
    let refunds = build_refunds(&mut orders);
    let tickets = build_tickets();
    let time = |day: i64, secs: i64| ts(at(tz, day, secs));
    let c = q(CONNECTION);
    let mut sql = String::from("BEGIN;\n");
    sql.push_str(SCHEMA);
    // `write!` to a String cannot fail.
    macro_rules! row {
        ($($arg:tt)*) => { writeln!(sql, $($arg)*).expect("writing to a String") };
    }

    for (i, title) in PRODUCTS.iter().enumerate() {
        row!(
            "INSERT INTO shopify_dim_products VALUES ({c}, {}, {});",
            9000 + i,
            q(title)
        );
    }

    // Number the orders so that the oldest late one is #10482.
    let oldest_late = orders
        .iter()
        .position(|o| o.fulfilled.is_none() && o.day == -6)
        .expect("the oldest late order");
    let first_number = 10_482 - oldest_late as i64;
    let mut line_item_id = 0i64;
    for (i, o) in orders.iter().enumerate() {
        let order_id = 700_000 + i as i64;
        // New customers who check out as guests have no customer record.
        let guest = !o.returning && i % 9 == 4;
        let customer_id = (!guest).then_some(500_000 + i as i64);
        if let Some(id) = customer_id {
            let lifetime_orders = if o.returning { 2 + i as i64 % 4 } else { 1 };
            row!("INSERT INTO shopify_dim_customers VALUES ({c}, {id}, {lifetime_orders});");
        }
        row!(
            "INSERT INTO shopify_fact_orders VALUES ({c}, {order_id}, {}, {}, {}, {}, {}, {}, {}, {});",
            q(&format!("#{}", first_number + i as i64)),
            n_opt(customer_id),
            q(&time(o.day, o.secs)),
            dollars(o.cents),
            q(o.status),
            o.paid as i64,
            o.fulfilled.is_some() as i64,
            q_opt(o.fulfilled.map(|(day, secs)| time(day, secs))),
        );
        for (n, &product) in o.items.iter().enumerate() {
            line_item_id += 1;
            row!(
                "INSERT INTO shopify_fact_order_line_items VALUES ({c}, {line_item_id}, {order_id}, {}, {}, 'M', {}, 1, {}, {});",
                9000 + product,
                q(&format!("{} - M", PRODUCTS[product])),
                q(&format!("SKU-{:03}-M", product + 1)),
                dollars(o.cents / o.items.len() as i64),
                o.refunded[n],
            );
        }
    }

    // Two voided orders, which no screen may count.
    for (n, (day, secs, cents)) in [(-1i64, 12 * 3600i64, 6400i64), (0, 10 * 3600, 5800)]
        .into_iter()
        .enumerate()
    {
        let order_id = 799_000 + n;
        row!(
            "INSERT INTO shopify_fact_orders VALUES ({c}, {order_id}, '#V{n}', NULL, {}, {}, 'voided', 0, 0, NULL);",
            q(&time(day, secs)),
            dollars(cents),
        );
        line_item_id += 1;
        row!(
            "INSERT INTO shopify_fact_order_line_items VALUES ({c}, {line_item_id}, {order_id}, 9000, 'Merino Crew - M', 'M', 'SKU-001-M', 1, {}, 0);",
            dollars(cents),
        );
    }

    for (n, r) in refunds.iter().enumerate() {
        row!(
            "INSERT INTO shopify_fact_refunds VALUES ({c}, {}, {}, {}, {}, {});",
            800_000 + n,
            700_000 + r.order,
            q(&time(r.day, r.secs)),
            dollars(r.cents),
            r.full as i64,
        );
    }

    let mut tags: Vec<&str> = vec!["order-status", "vip", "pre-order", "wismo"];
    let mut message_id = 0i64;
    let mut survey_id = 0i64;
    for (i, t) in tickets.iter().enumerate() {
        let ticket_id = 300_000 + i;
        let last_received = match t.wrote_again {
            Some(secs) => time(0, secs),
            None => time(t.day, t.secs),
        };
        row!(
            "INSERT INTO gorgias_fact_tickets VALUES ({c}, {ticket_id}, {}, {}, {}, {}, {}, {}, {}, {});",
            q(&t.subject),
            q(if t.open { "open" } else { "closed" }),
            t.spam as i64,
            q_opt(t.trashed.then(|| time(t.day, t.secs + 600))),
            q_opt(t.snoozed.then(|| time(1, 9 * 3600))),
            q(&time(t.day, t.secs)),
            n_opt(t.first_reply),
            q(&last_received),
        );
        if !t.tag.is_empty() {
            if !tags.contains(&t.tag) {
                tags.push(t.tag);
            }
            row!(
                "INSERT INTO gorgias_bridge_ticket_tags VALUES ({c}, {ticket_id}, {});",
                q(t.tag)
            );
        }
        // Messages: the customer's first, the agent's reply, and the
        // customer's next one if they wrote again.
        let mut messages = vec![(false, true, None::<String>, time(t.day, t.secs))];
        if let Some(reply) = t.first_reply {
            messages.push((true, true, None, time(t.day, t.secs + reply)));
        }
        if let Some(secs) = t.wrote_again {
            messages.push((false, true, None, time(0, secs)));
            // Things that must not count as a reply: an internal note, and
            // an agent message that was deleted.
            if i % 2 == 0 {
                messages.push((true, false, None, time(0, secs + 120)));
            } else {
                messages.push((true, true, Some(time(0, secs + 180)), time(0, secs + 120)));
            }
        }
        for (from_agent, public, deleted, sent) in messages {
            message_id += 1;
            row!(
                "INSERT INTO gorgias_fact_messages VALUES ({c}, {message_id}, {ticket_id}, {}, {}, {}, {});",
                from_agent as i64,
                public as i64,
                q_opt(deleted),
                q(&sent),
            );
        }
        if let Some(score) = t.survey {
            survey_id += 1;
            row!(
                "INSERT INTO gorgias_fact_csat_surveys VALUES ({c}, {survey_id}, {ticket_id}, {}, {}, {});",
                n_opt(score),
                score.is_some() as i64,
                q(&time(t.day + 1, t.secs)),
            );
        }
    }
    tags.sort();
    for tag in tags {
        row!("INSERT INTO gorgias_dim_tags VALUES ({c}, {});", q(tag));
    }

    sql.push_str("COMMIT;\n");
    sql
}
