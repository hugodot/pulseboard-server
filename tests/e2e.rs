//! A fake device (and a fake shop owner, and us) against a real server on
//! 127.0.0.1, over HTTP, start to finish.

use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use pulseboardserver::clock::FixedClock;
use pulseboardserver::config::Config;
use pulseboardserver::data::fixture::{FixtureWarehouse, seed};
use pulseboardserver::data::warehouse::{BoxFuture, Param, Row, Warehouse};
use pulseboardserver::db::shops::Shop;
use pulseboardserver::db::{self, devices, shops, store};
use pulseboardserver::error::Result;
use pulseboardserver::http::about;
use pulseboardserver::metrics::{ScreenData, ScreenKind, Thresholds};
use pulseboardserver::render::frame::Frame;
use pulseboardserver::render::screens::{self, status};
use pulseboardserver::settings::Settings;
use pulseboardserver::state::AppState;
use pulseboardserver::{cli, http, refresher, show};

const SHOP: &str = "Tidebreak Outfitters";
const MAC: &str = "AA:BB:CC:DD:EE:01";

fn at(text: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(text)
        .unwrap()
        .with_timezone(&Utc)
}

// The example data, presented as if it were a shop's real warehouse: the
// footer names the store, and stale data is noticed.
struct RealWarehouse {
    inner: FixtureWarehouse,
}

impl Warehouse for RealWarehouse {
    fn query<'a>(&'a self, shop: &'a Shop, sql: &'a str, params: &'a [Param]) -> BoxFuture<'a, Result<Vec<Row>>> {
        self.inner.query(shop, sql, params)
    }
    fn last_build_time<'a>(&'a self, shop: &'a Shop) -> BoxFuture<'a, Result<DateTime<Utc>>> {
        self.inner.last_build_time(shop)
    }
}

struct Server {
    state: AppState,
    clock: FixedClock,
    base: String,
    http: reqwest::Client,
}

impl Server {
    // A server whose clock reads 14:30 on the example day in New York,
    // with one shop.
    async fn start(config: Config, example: bool) -> Server {
        let clock = FixedClock::new(seed::now(chrono_tz::America::New_York));
        let warehouse: Arc<dyn Warehouse> = if example {
            Arc::new(FixtureWarehouse::new())
        } else {
            Arc::new(RealWarehouse {
                inner: FixtureWarehouse::new(),
            })
        };
        let pool = db::open(":memory:").await.unwrap();
        let state = AppState::assemble(config, pool, warehouse, Arc::new(clock.clone()));
        shops::add(&state.db, SHOP, "America/New_York", "USD")
            .await
            .unwrap();
        // The test shop is an existing shop with a list of its own, which it
        // keeps: Late orders first, not the order a new shop starts with.
        let shop = shops::require(&state.db, SHOP).await.unwrap();
        shops::save_settings(&state.db, shop.id, &shop_settings())
            .await
            .unwrap();
        refresher::refresh_all(&state).await.unwrap();

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let router = http::router(state.clone());
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        Server {
            state,
            clock,
            base,
            http,
        }
    }

    // Sign in to /admin the way a person does, and return the cookie header
    // their browser would send from then on.
    async fn sign_in(&self) -> String {
        let reply = self
            .http
            .post(format!("{}/admin/login", self.base))
            .form(&[("token", "admin-test-token")])
            .send()
            .await
            .unwrap();
        assert_eq!(reply.status(), 303);
        let set = header(&reply, "set-cookie").to_string();
        set.split(';').next().unwrap().to_string()
    }

    async fn shop(&self) -> Shop {
        shops::require(&self.state.db, SHOP).await.unwrap()
    }

    // Register one unit with the shop, the way we would before boxing.
    // Returns its token, which is what provisioning writes onto the device.
    async fn register_unit(&self) -> String {
        let out = cli::run(
            &self.state,
            &["device".into(), "register".into(), MAC.into(), SHOP.into()],
        )
        .await
        .unwrap();
        assert!(
            out.starts_with(&format!("Registered {MAC} for {SHOP}.")),
            "{out}"
        );
        token_in(&out)
    }

    // One wake-up of the device.
    async fn wake(&self, token: &str, reason: &str, etag: Option<&str>, firmware: &str) -> reqwest::Response {
        let mut request = self
            .http
            .get(format!("{}/devices/screen", self.base))
            .header("Authorization", format!("Bearer {token}"))
            .header("Accept", "application/octet-stream")
            .header("User-Agent", "Pulseboard-NOTE4")
            .header("X-Device-Mac", MAC)
            .header("X-Firmware-Version", firmware)
            .header("X-Wake-Reason", reason)
            .header("X-Battery-Mv", "3984")
            .header("X-Battery-Percent", "78")
            .header("X-Charging", "0")
            .header("X-Wifi-Rssi", "-61");
        if let Some(etag) = etag {
            request = request.header("If-None-Match", etag);
        }
        request.send().await.unwrap()
    }

    // One request for the shop's screens, as firmware 0.6.0 makes it. `keeps`
    // is how many screens the device can hold; `place` which of the screens
    // it holds is on its panel.
    async fn fetch(&self, token: &str, reason: &str, etag: Option<&str>, keeps: Option<u32>, place: Option<u32>) -> reqwest::Response {
        let mut extra = Vec::new();
        if let Some(place) = place {
            extra.push(("X-Screen-Index", place.to_string()));
        }
        self.fetch_with(token, reason, etag, keeps, "0.6.0", &extra)
            .await
    }

    // The same request with any firmware version and extra headers, for
    // standing in for older firmware.
    async fn fetch_with(&self, token: &str, reason: &str, etag: Option<&str>, keeps: Option<u32>, firmware: &str, extra: &[(&str, String)]) -> reqwest::Response {
        let mut request = self
            .http
            .get(format!("{}/devices/screens", self.base))
            .header("Authorization", format!("Bearer {token}"))
            .header("Accept", "application/octet-stream")
            .header("User-Agent", "Pulseboard-NOTE4")
            .header("X-Device-Mac", MAC)
            .header("X-Firmware-Version", firmware)
            .header("X-Wake-Reason", reason)
            .header("X-Battery-Mv", "3984")
            .header("X-Battery-Percent", "78")
            .header("X-Charging", "0")
            .header("X-Wifi-Rssi", "-61");
        if let Some(etag) = etag {
            request = request.header("If-None-Match", etag);
        }
        if let Some(keeps) = keeps {
            request = request.header("X-Max-Screens", keeps.to_string());
        }
        for (name, value) in extra {
            request = request.header(*name, value);
        }
        request.send().await.unwrap()
    }

    // The pictures the server should send for these screens, one after another.
    async fn expected_batch(&self, kinds: &[ScreenKind]) -> Vec<u8> {
        let mut all = Vec::new();
        for kind in kinds {
            all.extend(self.expected(*kind).await);
        }
        all
    }

    // What the server should draw for a screen of the shop right now.
    async fn expected(&self, kind: ScreenKind) -> Vec<u8> {
        let shop = self.shop().await;
        let settings = shops::settings(&self.state.db, shop.id).await.unwrap();
        let snapshot = store::snapshot(&self.state.db, shop.id, kind)
            .await
            .unwrap()
            .unwrap();
        show::draw(
            &self.state,
            &shop,
            &settings,
            &snapshot,
            self.state.clock.now(),
        )
        .1
        .into_screen()
        .to_vec()
    }
}

// The test shop's own screen list: the three screens an owner cannot get
// from their phone come first.
fn shop_screens() -> Vec<ScreenKind> {
    use ScreenKind::*;
    vec![
        LateOrders,
        WhereIsIt,
        Response,
        SalesToday,
        Refunds,
        ThisWeek,
        BestSellers,
        Customers,
        Satisfaction,
        Topics,
    ]
}

// The test shop's settings: the defaults, with its own screen list.
fn shop_settings() -> Settings {
    Settings {
        screens: shop_screens(),
        ..Settings::default()
    }
}

// The device token in what `device register` printed: the line that is
// 64 hex characters and nothing else.
fn token_in(out: &str) -> String {
    out.lines()
        .map(str::trim)
        .find(|l| l.len() == 64 && l.chars().all(|c| c.is_ascii_hexdigit()))
        .unwrap_or_else(|| panic!("no token in: {out}"))
        .to_string()
}

fn header<'a>(response: &'a reqwest::Response, name: &str) -> &'a str {
    response
        .headers()
        .get(name)
        .map(|v| v.to_str().unwrap())
        .unwrap_or_default()
}

fn firmware_dir(test: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("pulseboard-e2e-{test}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("pulseboard-0.3.0.bin"), b"firmware image").unwrap();
    dir
}

#[tokio::test]
async fn a_registered_unit_from_first_wake_to_revoked() {
    let mut config = Config::for_tests();
    config.firmware_dir = firmware_dir("registered");
    let server = Server::start(config, false).await;
    let token = server.register_unit().await;
    let shop = server.shop().await;
    // This shop keeps one screen up until DOWN is pressed. (Screens that
    // move on by themselves have their own test.)
    let steady = Settings {
        rotate_screens: false,
        ..shop_settings()
    };
    shops::save_settings(&server.state.db, shop.id, &steady)
        .await
        .unwrap();

    // First wake after provisioning: "Hello, <store>", for one minute.
    let r = server.wake(&token, "boot", None, "0.2.0").await;
    assert_eq!(r.status(), 200);
    assert_eq!(header(&r, "x-refresh-seconds"), "60");
    let hello = r.bytes().await.unwrap();
    let frame = Frame {
        store: Some(shop.name.clone()),
        updated: "14:30".into(),
    };
    assert_eq!(
        hello.to_vec(),
        status::hello("Tidebreak Outfitters", &frame)
            .into_screen()
            .to_vec()
    );

    // A timer wake: exactly 15,000 bytes, with a length and an ETag. A new
    // shop's first screen is Late orders.
    let r = server.wake(&token, "timer", None, "0.2.0").await;
    assert_eq!(r.status(), 200);
    assert_eq!(header(&r, "content-length"), "15000");
    assert_eq!(header(&r, "content-type"), "application/octet-stream");
    assert_eq!(header(&r, "x-refresh-seconds"), "600");
    assert_eq!(
        header(&r, "x-firmware-url"),
        "",
        "no rollout, no firmware address"
    );
    let etag = header(&r, "etag").to_string();
    assert!(etag.starts_with('"') && etag.len() < 64, "{etag}");
    let late_orders = r.bytes().await.unwrap();
    assert_eq!(late_orders.len(), 15_000);
    assert_eq!(
        late_orders.to_vec(),
        server.expected(ScreenKind::LateOrders).await
    );

    // The same request again, saying what is on the panel: 304, nothing to draw.
    let r = server.wake(&token, "timer", Some(&etag), "0.2.0").await;
    assert_eq!(r.status(), 304);
    assert_eq!(header(&r, "etag"), etag);
    assert_eq!(header(&r, "x-refresh-seconds"), "600");
    assert!(r.bytes().await.unwrap().is_empty());

    // OK (refresh) keeps the screen. DOWN moves to the next in the shop's list.
    let r = server
        .wake(&token, "button_refresh", Some(&etag), "0.2.0")
        .await;
    assert_eq!(r.status(), 304);
    let r = server
        .wake(&token, "button_next", Some(&etag), "0.2.0")
        .await;
    assert_eq!(r.status(), 200);
    let next_etag = header(&r, "etag").to_string();
    assert_ne!(next_etag, etag);
    assert_eq!(
        r.bytes().await.unwrap().to_vec(),
        server.expected(ScreenKind::WhereIsIt).await
    );
    // The timer then stays on it.
    let r = server
        .wake(&token, "timer", Some(&next_etag), "0.2.0")
        .await;
    assert_eq!(r.status(), 304);

    // 22:00 in the shop's time zone: sleep until 07:00, nine hours on.
    server.clock.set(at("2026-12-10T03:00:00Z"));
    let r = server
        .wake(&token, "timer", Some(&next_etag), "0.2.0")
        .await;
    assert_eq!(header(&r, "x-refresh-seconds"), (9 * 3600).to_string());
    server.clock.set(seed::now(shop.timezone));

    // Firmware: only once the rollout is on, and only for an older version.
    shops::edit(&server.state.db, SHOP, None, None, None, Some(true))
        .await
        .unwrap();
    let r = server
        .wake(&token, "timer", Some(&next_etag), "0.2.0")
        .await;
    assert_eq!(
        header(&r, "x-firmware-url"),
        "https://pulseboard.test/firmware/pulseboard-0.3.0.bin"
    );
    let r = server
        .wake(&token, "timer", Some(&next_etag), "0.3.0")
        .await;
    assert_eq!(header(&r, "x-firmware-url"), "");
    let image = server
        .http
        .get(format!("{}/firmware/pulseboard-0.3.0.bin", server.base))
        .send()
        .await
        .unwrap();
    assert_eq!(image.bytes().await.unwrap().as_ref(), b"firmware image");
    let outside = server
        .http
        .get(format!("{}/firmware/..%2Fpulseboard.db", server.base))
        .send()
        .await
        .unwrap();
    assert_eq!(outside.status(), 404);

    // Every check-in was recorded, with the battery and signal it reported.
    let device = devices::find(&server.state.db, MAC).await.unwrap();
    assert_eq!(device.current_screen.as_deref(), Some("where_is_it"));
    assert_eq!(
        (
            device.last.battery_mv,
            device.last.battery_percent,
            device.last.wifi_rssi
        ),
        (Some(3984), Some(78), Some(-61))
    );
    assert_eq!(device.last.firmware.as_deref(), Some("0.3.0"));
    assert_eq!(
        devices::check_in_count(&server.state.db, device.id)
            .await
            .unwrap(),
        9
    );

    // A wrong token, no token, and a revoked token are all 401.
    assert_eq!(
        server
            .wake("not-the-token", "timer", None, "0.2.0")
            .await
            .status(),
        401
    );
    let bare = server
        .http
        .get(format!("{}/devices/screen", server.base))
        .header("X-Device-Mac", MAC)
        .send()
        .await
        .unwrap();
    assert_eq!(bare.status(), 401);
    let out = cli::run(
        &server.state,
        &["device".into(), "revoke".into(), MAC.into()],
    )
    .await
    .unwrap();
    assert!(out.contains("revoked"), "{out}");
    assert_eq!(
        server.wake(&token, "timer", None, "0.2.0").await.status(),
        401
    );
}

#[tokio::test]
async fn the_display_works_through_the_screens_by_itself() {
    let server = Server::start(Config::for_tests(), false).await;
    let token = server.register_unit().await;
    let shop = server.shop().await;
    // What the device was last sent, as the admin page would show it.
    let showing = || async {
        devices::find(&server.state.db, MAC)
            .await
            .unwrap()
            .current_screen
            .unwrap()
    };
    // A new shop's screens, in order: all ten.
    let order: Vec<&str> = shop_screens().iter().map(|k| k.key()).collect();
    assert_eq!(order.len(), 10);
    assert!(
        Settings::default().rotate_screens,
        "a new shop's screens rotate"
    );

    // Hello first. The timer then shows the first screen: it is not skipped.
    server.wake(&token, "boot", None, "0.4.0").await;
    assert_eq!(showing().await, "hello");
    let r = server.wake(&token, "timer", None, "0.4.0").await;
    let mut etag = header(&r, "etag").to_string();
    assert_eq!(
        r.bytes().await.unwrap().to_vec(),
        server.expected(ScreenKind::LateOrders).await
    );

    // Every timed update after that is a new picture: the next screen in
    // the list, round and round.
    for step in 1..=12 {
        let r = server.wake(&token, "timer", Some(&etag), "0.4.0").await;
        assert_eq!(
            r.status(),
            200,
            "step {step}: a different screen, so a full picture"
        );
        assert_eq!(header(&r, "x-refresh-seconds"), "600");
        assert_ne!(header(&r, "etag"), etag);
        etag = header(&r, "etag").to_string();
        assert_eq!(r.bytes().await.unwrap().len(), 15_000);
        assert_eq!(showing().await, order[step % order.len()], "step {step}");
    }
    // Twelve steps from the first of ten: back round to the third.
    assert_eq!(showing().await, "response");

    // OK refreshes the screen that is up: same picture, nothing to draw.
    let r = server
        .wake(&token, "button_refresh", Some(&etag), "0.4.0")
        .await;
    assert_eq!(r.status(), 304);
    assert_eq!(showing().await, "response");
    // DOWN still skips ahead, and the timer carries on from there.
    server
        .wake(&token, "button_next", Some(&etag), "0.4.0")
        .await;
    assert_eq!(showing().await, "sales_today");
    server.wake(&token, "timer", None, "0.4.0").await;
    assert_eq!(showing().await, "refunds");

    // The owner switches it off on the settings page: the screen stays put.
    let link = store::create_settings_link(&server.state.db, shop.id)
        .await
        .unwrap();
    let page = server
        .http
        .get(format!("{}/s/{link}", server.base))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        page.contains("name=\"rotate_screens\" id=\"rotate_screens\" checked"),
        "{page}"
    );
    let mut form: Vec<(&str, &str)> = order
        .iter()
        .flat_map(|k| [("order", *k), ("show", *k)])
        .collect();
    // An unticked box is simply absent from what the browser sends.
    form.extend([
        ("handling_days", "2"),
        ("ship_cutoff", "16:00"),
        ("quiet_start", "22:00"),
        ("quiet_end", "07:00"),
        ("reply_goal_minutes", "60"),
    ]);
    let saved = server
        .http
        .post(format!("{}/s/{link}", server.base))
        .form(&form)
        .send()
        .await
        .unwrap();
    assert_eq!(saved.status(), 303);
    assert!(
        !shops::settings(&server.state.db, shop.id)
            .await
            .unwrap()
            .rotate_screens
    );
    let r = server.wake(&token, "timer", None, "0.4.0").await;
    let etag = header(&r, "etag").to_string();
    assert_eq!(showing().await, "refunds");
    let r = server.wake(&token, "timer", Some(&etag), "0.4.0").await;
    assert_eq!(r.status(), 304, "same screen, same picture");
    let page = server
        .http
        .get(format!("{}/s/{link}", server.base))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        page.contains("name=\"rotate_screens\" id=\"rotate_screens\">"),
        "unticked now: {page}"
    );

    // DOWN on the Hello screen shows the first screen too, not the second.
    let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let out = cli::run(&server.state, &args(&["device", "register", MAC, SHOP]))
        .await
        .unwrap();
    let token = token_in(&out);
    server.wake(&token, "boot", None, "0.4.0").await;
    assert_eq!(showing().await, "hello");
    server.wake(&token, "button_next", None, "0.4.0").await;
    assert_eq!(showing().await, "late_orders");
}

#[tokio::test]
async fn a_device_holds_the_first_five_screens() {
    use ScreenKind::*;
    let mut config = Config::for_tests();
    config.firmware_dir = firmware_dir("batches");
    // The example warehouse: its numbers never count as stale, so the clock
    // can be moved to the evening below.
    let server = Server::start(config, true).await;
    let token = server.register_unit().await;
    let shop = server.shop().await;
    // This shop is a new one: it has the settings a new shop starts with.
    shops::save_settings(&server.state.db, shop.id, &Settings::default())
        .await
        .unwrap();
    let device = || async { devices::find(&server.state.db, MAC).await.unwrap() };
    // A new shop's list is the ten screens in the order they are numbered,
    // so the five it is sent are the first five drafts.
    assert_eq!(Settings::default().screens, ScreenKind::ALL.to_vec());
    let five = [SalesToday, LateOrders, WhereIsIt, Response, Refunds];
    assert_eq!(&ScreenKind::ALL[..5], &five);
    let the_five = server.expected_batch(&five).await;

    // First power-on: Hello alone, for a minute.
    let r = server.fetch(&token, "boot", None, Some(8), None).await;
    assert_eq!(r.status(), 200);
    assert_eq!(header(&r, "x-refresh-seconds"), "60");
    assert_eq!(r.bytes().await.unwrap().len(), 15_000);
    assert_eq!(device().await.showing(), "hello");

    // Then the five in one answer: 75,000 bytes, ten minutes each, fresh
    // for fifty, and the timer moves on.
    let r = server.fetch(&token, "timer", None, Some(8), Some(0)).await;
    assert_eq!(r.status(), 200);
    assert_eq!(header(&r, "content-length"), "75000");
    assert_eq!(header(&r, "content-type"), "application/octet-stream");
    assert_eq!(header(&r, "x-refresh-seconds"), "600");
    assert_eq!(header(&r, "x-batch-seconds"), "3000");
    assert_eq!(header(&r, "x-rotate"), "1");
    assert_eq!(header(&r, "x-firmware-url"), "");
    let etag = header(&r, "etag").to_string();
    assert_eq!(r.bytes().await.unwrap().to_vec(), the_five);
    assert_eq!(device().await.showing(), "sales_today (1 of 5)");

    // It is always those five, in that order, wherever the device has got
    // to and whatever made it ask. The device keeps its own place; the
    // server records it, so the admin page can say what it shows.
    for (reason, place, shows) in [
        ("timer", 4, "refunds (5 of 5)"),
        ("button_refresh", 2, "where_is_it (3 of 5)"),
        ("boot", 0, "sales_today (1 of 5)"),
    ] {
        let r = server
            .fetch(&token, reason, None, Some(8), Some(place))
            .await;
        assert_eq!(header(&r, "etag"), etag, "{reason}");
        assert_eq!(r.bytes().await.unwrap().to_vec(), the_five, "{reason}");
        let now = device().await;
        assert_eq!(
            (now.showing().as_str(), now.screen_pos, now.batch_count),
            (shows, place as i64, 5)
        );
    }
    // A place past the end is recorded as the last screen, not trusted.
    server.fetch(&token, "timer", None, Some(8), Some(99)).await;
    assert_eq!(device().await.showing(), "refunds (5 of 5)");

    // A device that already holds them is told so, and sent nothing.
    let r = server
        .fetch(&token, "timer", Some(&etag), Some(8), Some(3))
        .await;
    assert_eq!(r.status(), 304);
    assert_eq!(
        (
            header(&r, "etag"),
            header(&r, "x-refresh-seconds"),
            header(&r, "x-batch-seconds"),
            header(&r, "x-rotate")
        ),
        (etag.as_str(), "600", "3000", "1")
    );
    assert!(r.bytes().await.unwrap().is_empty());
    assert_eq!(device().await.showing(), "response (4 of 5)");

    // Firmware 0.5.0 says how many screens it has shown, and expects the
    // next five. It gets the same five back, which is how it wraps.
    let shown = [("X-Screens-Shown", "5".to_string())];
    let r = server
        .fetch_with(&token, "timer", None, Some(8), "0.5.0", &shown)
        .await;
    assert_eq!(r.bytes().await.unwrap().to_vec(), the_five);
    let r = server
        .fetch_with(&token, "timer", Some(&etag), Some(8), "0.5.0", &shown)
        .await;
    assert_eq!(r.status(), 304);
    let r = server
        .fetch_with(&token, "button_next", None, Some(8), "0.5.0", &shown)
        .await;
    assert_eq!(header(&r, "etag"), etag);
    assert_eq!(device().await.showing(), "sales_today (1 of 5)");

    // A device that can keep three gets the first three. One that does not
    // say gets the first one.
    let r = server.fetch(&token, "timer", None, Some(3), Some(0)).await;
    assert_eq!(
        r.bytes().await.unwrap().to_vec(),
        server.expected_batch(&five[..3]).await
    );
    let r = server.fetch(&token, "timer", None, None, Some(0)).await;
    assert_eq!(
        r.bytes().await.unwrap().to_vec(),
        server.expected_batch(&five[..1]).await
    );
    assert_eq!(device().await.showing(), "sales_today");

    // A shop with seven screens in its list: the device gets the first five
    // of those, in the shop's order. The other two stay in the list.
    let seven = vec![
        Topics,
        Customers,
        BestSellers,
        ThisWeek,
        Refunds,
        Response,
        WhereIsIt,
    ];
    let chosen = Settings {
        screens: seven.clone(),
        ..Settings::default()
    };
    shops::save_settings(&server.state.db, shop.id, &chosen)
        .await
        .unwrap();
    let r = server
        .fetch(&token, "timer", Some(&etag), Some(8), Some(0))
        .await;
    assert_eq!(r.status(), 200, "different screens now");
    assert_eq!(header(&r, "content-length"), "75000");
    assert_eq!(
        r.bytes().await.unwrap().to_vec(),
        server.expected_batch(&seven[..5]).await
    );
    assert_eq!(
        shops::settings(&server.state.db, shop.id)
            .await
            .unwrap()
            .screens,
        seven
    );
    // A shop with three screens: those three.
    let three = Settings {
        screens: vec![SalesToday, Refunds, Topics],
        ..Settings::default()
    };
    shops::save_settings(&server.state.db, shop.id, &three)
        .await
        .unwrap();
    let r = server.fetch(&token, "timer", None, Some(8), Some(4)).await;
    assert_eq!(header(&r, "content-length"), "45000");
    assert_eq!(device().await.showing(), "topics (3 of 3)");

    // A shop that keeps one screen up still gets its five: the buttons step
    // through them. The device is told the timer should leave them alone.
    let steady = Settings {
        rotate_screens: false,
        ..Settings::default()
    };
    shops::save_settings(&server.state.db, shop.id, &steady)
        .await
        .unwrap();
    let r = server.fetch(&token, "timer", None, Some(8), Some(1)).await;
    assert_eq!(
        (header(&r, "content-length"), header(&r, "x-rotate")),
        ("75000", "0")
    );
    assert_eq!(header(&r, "etag"), etag);

    // Quiet hours. At 21:35 they begin in 25 minutes: the five are sent,
    // but go stale then, so the device asks again as the night begins.
    shops::save_settings(&server.state.db, shop.id, &Settings::default())
        .await
        .unwrap();
    server.clock.set(at("2026-12-10T02:35:00Z"));
    let r = server.fetch(&token, "timer", None, Some(8), Some(0)).await;
    assert_eq!(
        (
            header(&r, "content-length"),
            header(&r, "x-refresh-seconds"),
            header(&r, "x-batch-seconds")
        ),
        ("75000", "600", "1500")
    );
    // At 22:30: one screen, the one the device has up, kept until 07:00.
    server.clock.set(at("2026-12-10T03:30:00Z"));
    let r = server.fetch(&token, "timer", None, Some(8), Some(3)).await;
    assert_eq!(
        (
            header(&r, "content-length"),
            header(&r, "x-refresh-seconds")
        ),
        ("15000", "30600")
    );
    assert_eq!(
        r.bytes().await.unwrap().to_vec(),
        server.expected_batch(&[Response]).await
    );
    assert_eq!(device().await.showing(), "response");

    // New firmware is offered on this request too.
    server.clock.set(seed::now(chrono_tz::America::New_York));
    cli::run(
        &server.state,
        &["device".into(), "rollout".into(), MAC.into(), "on".into()],
    )
    .await
    .unwrap();
    let r = server.fetch(&token, "timer", None, Some(8), Some(0)).await;
    assert_eq!(header(&r, "x-firmware-url"), "");
    let r = server
        .fetch_with(&token, "timer", None, Some(8), "0.2.0", &[])
        .await;
    assert_eq!(
        header(&r, "x-firmware-url"),
        "https://pulseboard.test/firmware/pulseboard-0.3.0.bin"
    );

    // A token we do not know, or one we revoked, gets nothing.
    assert_eq!(
        server
            .fetch("not-the-token", "timer", None, Some(8), None)
            .await
            .status(),
        401
    );
    cli::run(
        &server.state,
        &["device".into(), "revoke".into(), MAC.into()],
    )
    .await
    .unwrap();
    assert_eq!(
        server
            .fetch(&token, "timer", None, Some(8), None)
            .await
            .status(),
        401
    );
}

#[tokio::test]
async fn stale_data_shows_data_delayed_and_fresh_data_names_the_store() {
    let server = Server::start(Config::for_tests(), false).await;
    let token = server.register_unit().await;
    let shop = server.shop().await;
    server.wake(&token, "boot", None, "0.2.0").await; // The hello.

    // Two hours after the last build the numbers still show.
    server
        .clock
        .set(seed::now(shop.timezone) + Duration::hours(2));
    let fresh = server
        .wake(&token, "timer", None, "0.2.0")
        .await
        .bytes()
        .await
        .unwrap();
    assert_eq!(
        fresh.to_vec(),
        server.expected(ScreenKind::LateOrders).await
    );
    assert_eq!(
        devices::find(&server.state.db, MAC)
            .await
            .unwrap()
            .current_screen
            .as_deref(),
        Some("late_orders")
    );

    // Past three hours the device is told the data is delayed, with the
    // time it was last good.
    server
        .clock
        .set(seed::now(shop.timezone) + Duration::hours(3) + Duration::minutes(1));
    let stale = server
        .wake(&token, "timer", None, "0.2.0")
        .await
        .bytes()
        .await
        .unwrap();
    let frame = Frame {
        store: Some(shop.name.clone()),
        updated: "14:30".into(),
    };
    assert_eq!(
        stale.to_vec(),
        status::data_delayed("Wednesday 14:30", &frame)
            .into_screen()
            .to_vec()
    );
    assert_eq!(
        devices::find(&server.state.db, MAC)
            .await
            .unwrap()
            .current_screen
            .as_deref(),
        Some("data_delayed")
    );
}

#[tokio::test]
async fn a_device_cannot_register_itself() {
    let server = Server::start(Config::for_tests(), true).await;
    // The address old firmware posted to is gone.
    let reply = server
        .http
        .post(format!("{}/devices/register", server.base))
        .header("X-Device-Mac", MAC)
        .json(&serde_json::json!({ "mac": MAC, "model": "zectrix-note4", "firmware": "0.3.0" }))
        .send()
        .await
        .unwrap();
    assert_eq!(reply.status(), 404);
    // A device nobody registered is turned away, whatever it sends, and
    // leaves no record behind.
    for token in ["", "anything", "0000000000000000"] {
        assert_eq!(
            server.wake(token, "boot", None, "0.4.0").await.status(),
            401
        );
    }
    assert!(devices::list(&server.state.db).await.unwrap().is_empty());
    assert_eq!(shops::list(&server.state.db).await.unwrap().len(), 1);
}

#[tokio::test]
async fn the_bench_tool_registers_a_device_with_a_business() {
    let server = Server::start(Config::for_tests(), false).await;
    let post = |admin: Option<&'static str>, body: serde_json::Value| {
        let mut request = server
            .http
            .post(format!("{}/admin/devices", server.base))
            .json(&body);
        if let Some(admin) = admin {
            request = request.header("Authorization", format!("Bearer {admin}"));
        }
        request.send()
    };
    let unit = serde_json::json!({ "device_id": "aa-bb-cc-dd-ee-01", "shop": SHOP });

    // Only we can register a device.
    assert_eq!(post(None, unit.clone()).await.unwrap().status(), 401);
    assert_eq!(
        post(Some("not-the-admin-token"), unit.clone())
            .await
            .unwrap()
            .status(),
        401
    );
    assert!(devices::list(&server.state.db).await.unwrap().is_empty());

    let reply = post(Some("admin-test-token"), unit.clone()).await.unwrap();
    assert_eq!(reply.status(), 201);
    let reply: serde_json::Value = reply.json().await.unwrap();
    assert_eq!(reply["device_id"], MAC);
    assert_eq!(reply["shop"], SHOP);
    assert!(reply.get("shop_name").is_none());
    assert_eq!(reply["replaced"], false);
    let token = reply["device_token"].as_str().unwrap().to_string();
    assert_eq!(token.len(), 64);

    // The device is linked to that business from its very first wake-up.
    let shop = server.shop().await;
    let device = devices::find(&server.state.db, MAC).await.unwrap();
    assert_eq!(
        (device.state, device.shop_id),
        (devices::DeviceState::Registered, Some(shop.id))
    );
    let r = server.wake(&token, "boot", None, "0.4.0").await;
    assert_eq!(r.status(), 200);
    let frame = Frame {
        store: Some(shop.name.clone()),
        updated: "14:30".into(),
    };
    assert_eq!(
        r.bytes().await.unwrap().to_vec(),
        status::hello("Tidebreak Outfitters", &frame)
            .into_screen()
            .to_vec()
    );
    let r = server.wake(&token, "timer", None, "0.4.0").await;
    assert_eq!(
        r.bytes().await.unwrap().to_vec(),
        server.expected(ScreenKind::LateOrders).await
    );

    // The server keeps a hash, never the token.
    let (stored,): (String,) = sqlx::query_as("SELECT group_concat(token_hash) FROM devices")
        .fetch_one(&server.state.db)
        .await
        .unwrap();
    assert!(!stored.contains(&token));

    // Provisioning the same unit again gives it a new token. The old one
    // stops working.
    let again: serde_json::Value = post(Some("admin-test-token"), unit)
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(again["replaced"], true);
    let new_token = again["device_token"].as_str().unwrap().to_string();
    assert_ne!(new_token, token);
    // The unit is still listed once, with the check-ins it made before.
    let listed = devices::list(&server.state.db).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert!(
        devices::check_in_count(&server.state.db, listed[0].id)
            .await
            .unwrap()
            > 0
    );
    assert_eq!(
        server.wake(&token, "timer", None, "0.4.0").await.status(),
        401
    );
    assert_eq!(
        server
            .wake(&new_token, "timer", None, "0.4.0")
            .await
            .status(),
        200
    );

    // Mistakes are named, and register nothing.
    let bad = post(
        Some("admin-test-token"),
        serde_json::json!({ "device_id": "AA:BB:CC:DD:EE:02", "shop": "Nobody We Know" }),
    )
    .await
    .unwrap();
    assert_eq!(bad.status(), 400);
    assert!(bad.text().await.unwrap().contains("Nobody We Know"));
    let bad = post(
        Some("admin-test-token"),
        serde_json::json!({ "device_id": "the one on my desk", "shop": SHOP }),
    )
    .await
    .unwrap();
    assert_eq!(bad.status(), 400);
    assert!(bad.text().await.unwrap().contains("not a device ID"));
    assert_eq!(devices::list(&server.state.db).await.unwrap().len(), 1);

    // With no admin token set, the address does not exist.
    let mut config = Config::for_tests();
    config.admin_token = None;
    let closed = Server::start(config, true).await;
    let reply = closed
        .http
        .post(format!("{}/admin/devices", closed.base))
        .header("Authorization", "Bearer admin-test-token")
        .json(&serde_json::json!({ "device_id": MAC, "shop": SHOP }))
        .send()
        .await
        .unwrap();
    assert_eq!(reply.status(), 404);
}

#[tokio::test]
async fn the_owner_changes_settings_and_the_next_screen_shows_them() {
    let server = Server::start(Config::for_tests(), false).await;
    let token = server.register_unit().await;
    let shop = server.shop().await;
    server.wake(&token, "boot", None, "0.2.0").await;
    let before = server
        .wake(&token, "timer", None, "0.2.0")
        .await
        .bytes()
        .await
        .unwrap();

    // We make a link and send it to the owner.
    let out = cli::run(&server.state, &["settings-link".into(), SHOP.into()])
        .await
        .unwrap();
    let link = out
        .lines()
        .next()
        .unwrap()
        .rsplit('/')
        .next()
        .unwrap()
        .to_string();
    assert!(out.starts_with("https://pulseboard.test/s/"), "{out}");

    let page = server
        .http
        .get(format!("{}/s/{link}", server.base))
        .send()
        .await
        .unwrap();
    assert_eq!(page.status(), 200);
    let html = page.text().await.unwrap();
    assert!(
        html.contains("Tidebreak Outfitters") && html.contains("Handling time") && html.contains("order-status"),
        "{html}"
    );
    assert!(html.contains("/preview/late_orders.png"));
    // Every screen has its numbers from the warehouse: all ten are shown.
    for kind in ScreenKind::ALL {
        assert!(
            html.contains(&format!("/preview/{}.png", kind.key())),
            "{kind:?}"
        );
    }
    let lower = html.to_lowercase();
    assert!(
        !lower.contains("ad return") && !html.contains("Meta") && !html.contains("Google"),
        "there is no ad spend to show or connect: {html}"
    );
    assert!(
        !lower.contains("conversion") && !lower.contains("connect") && !html.contains("Shopify"),
        "there is no account to connect: {html}"
    );

    // A preview is the PNG of what the device shows.
    let preview = server
        .http
        .get(format!("{}/s/{link}/preview/late_orders.png", server.base))
        .send()
        .await
        .unwrap();
    assert_eq!(header(&preview, "content-type"), "image/png");
    let png = preview.bytes().await.unwrap();
    assert_eq!(
        pulseboardserver::render::png::decode(&png)
            .unwrap()
            .to_vec(),
        before.to_vec()
    );

    // The owner puts Sales today first, drops the rest but Late orders, and
    // sets a 3-day handling time.
    let form = [
        ("order", "sales_today"),
        ("show", "sales_today"),
        ("order", "late_orders"),
        ("show", "late_orders"),
        ("order", "response"),
        ("handling_days", "3"),
        ("ship_cutoff", "15:00"),
        ("wismo_tag", "order-status"),
        ("quiet_hours", "on"),
        ("quiet_start", "22:00"),
        ("quiet_end", "07:00"),
        ("late_orders", "10"),
        ("first_reply_minutes", "120"),
        ("reply_goal_minutes", "60"),
    ];
    let saved = server
        .http
        .post(format!("{}/s/{link}", server.base))
        .form(&form)
        .send()
        .await
        .unwrap();
    assert_eq!(saved.status(), 303);
    assert_eq!(header(&saved, "location"), format!("/s/{link}?saved=1"));

    let settings = shops::settings(&server.state.db, shop.id).await.unwrap();
    assert_eq!(
        settings.screens,
        vec![ScreenKind::SalesToday, ScreenKind::LateOrders]
    );
    assert_eq!(
        (settings.handling_days, settings.ship_cutoff.as_str()),
        (3, "15:00")
    );

    // The device's very next wake-up shows the new first screen...
    let r = server.wake(&token, "timer", None, "0.2.0").await;
    assert_eq!(
        r.bytes().await.unwrap().to_vec(),
        server.expected(ScreenKind::SalesToday).await
    );
    // ...and DOWN shows Late orders worked out with the new handling time.
    let r = server.wake(&token, "button_next", None, "0.2.0").await;
    let late = r.bytes().await.unwrap();
    assert_ne!(late.to_vec(), before.to_vec());
    assert_eq!(late.to_vec(), server.expected(ScreenKind::LateOrders).await);
    let snapshot = store::snapshot(&server.state.db, shop.id, ScreenKind::LateOrders)
        .await
        .unwrap()
        .unwrap();
    let ScreenData::LateOrders(numbers) = snapshot.data else {
        panic!("late orders")
    };
    assert_eq!(
        (numbers.late, numbers.handling_days, numbers.cutoff.as_str()),
        (5, 3, "15:00")
    );
    // The list has two screens now, so DOWN wraps back to the first.
    let r = server.wake(&token, "button_next", None, "0.2.0").await;
    assert_eq!(
        r.bytes().await.unwrap().to_vec(),
        server.expected(ScreenKind::SalesToday).await
    );

    // A value that makes no sense is refused and nothing changes.
    let bad = server
        .http
        .post(format!("{}/s/{link}", server.base))
        .form(&[
            ("order", "sales_today"),
            ("show", "sales_today"),
            ("handling_days", "0"),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(bad.status(), 400);
    assert!(bad.text().await.unwrap().contains("handling time must be"));
    assert_eq!(
        shops::settings(&server.state.db, shop.id)
            .await
            .unwrap()
            .handling_days,
        3
    );

    // A made-up link is a 404. So is the real one once revoked.
    assert_eq!(
        server
            .http
            .get(format!("{}/s/made-up", server.base))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    cli::run(
        &server.state,
        &["settings-link".into(), SHOP.into(), "--revoke".into()],
    )
    .await
    .unwrap();
    assert_eq!(
        server
            .http
            .get(format!("{}/s/{link}", server.base))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        server
            .http
            .post(format!("{}/s/{link}", server.base))
            .form(&form)
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
}

#[tokio::test]
async fn there_is_no_account_to_connect() {
    let server = Server::start(Config::for_tests(), true).await;
    let shop = server.shop().await;
    // Every screen comes from the warehouse, so a new shop has all of them.
    assert_eq!(
        show::available(&server.state, &shop, &Settings::default())
            .await
            .unwrap(),
        ScreenKind::ALL.to_vec()
    );
    assert_eq!(ScreenKind::from_key("conversion"), None);

    // The addresses that connected Shopify, Meta and Google Ads are gone.
    let link = store::create_settings_link(&server.state.db, shop.id)
        .await
        .unwrap();
    for provider in ["shopify", "meta", "google_ads"] {
        for address in [
            format!("{}/s/{link}/connect/{provider}", server.base),
            format!("{}/oauth/{provider}/callback?state=x&code=y", server.base),
            format!("{}/s/{link}/preview/conversion.png", server.base),
        ] {
            let reply = server.http.get(&address).send().await.unwrap();
            assert_eq!(reply.status(), 404, "{address}");
        }
        let reply = server
            .http
            .post(format!("{}/s/{link}/disconnect/{provider}", server.base))
            .send()
            .await
            .unwrap();
        assert_eq!(reply.status(), 404, "{provider}");
    }

    // So is the command that pretended Shopify was connected.
    let args: Vec<String> = ["shop", "example-connections", SHOP]
        .map(String::from)
        .to_vec();
    assert!(cli::run(&server.state, &args).await.is_err());
    for help in [
        &["help"][..],
        &["shop", "--help"],
        &["shop", "add", "--help"],
    ] {
        let args: Vec<String> = help.iter().map(|s| s.to_string()).collect();
        let help = cli::run(&server.state, &args).await.unwrap();
        assert!(
            !help.contains("example-connections") && !help.contains("Shopify"),
            "{help}"
        );
    }
}

#[tokio::test]
async fn the_root_sends_a_visitor_to_the_about_page() {
    let server = Server::start(Config::for_tests(), true).await;
    let get = |path: String| server.http.get(format!("{}{path}", server.base)).send();

    // Nothing lives at the root itself.
    let reply = get("/".into()).await.unwrap();
    assert_eq!(reply.status(), 307);
    assert_eq!(header(&reply, "location"), "/about");

    // The page needs no sign-in.
    let reply = get("/about".into()).await.unwrap();
    assert_eq!(reply.status(), 200);
    assert!(header(&reply, "content-type").starts_with("text/html"));
    let page = reply.text().await.unwrap();
    assert!(page.contains("<title>Pulseboard</title>"));

    // Each picture on it is an example screen, pixel for pixel what a
    // device would be sent.
    for kind in about::SHOWN.into_iter().chain([about::HERO]) {
        let path = about::picture_path(kind);
        assert!(page.contains(&format!("src=\"{path}\"")), "{kind:?}");
        let reply = get(path).await.unwrap();
        assert_eq!(reply.status(), 200, "{kind:?}");
        assert_eq!(header(&reply, "content-type"), "image/png");
        let drawn = pulseboardserver::render::png::decode(&reply.bytes().await.unwrap()).unwrap();
        let expected = screens::render(
            &ScreenData::example(kind),
            &Frame::example(),
            &Thresholds::default(),
        )
        .into_screen();
        assert!(drawn == expected, "{kind:?}");
    }

    // Only the data screens have a picture, and only as a PNG.
    for file in ["conversion.png", "status_hello.png", "sales_today"] {
        let reply = get(format!("/about/screens/{file}")).await.unwrap();
        assert_eq!(reply.status(), 404, "{file}");
    }
}

#[tokio::test]
async fn the_admin_page_lists_devices_and_flags_the_quiet_ones() {
    let server = Server::start(Config::for_tests(), false).await;
    let token = server.register_unit().await;
    let cookie = server.sign_in().await;
    // The page, as a signed-in browser gets it.
    let admin = || {
        server
            .http
            .get(format!("{}/admin", server.base))
            .header("Cookie", &cookie)
            .send()
    };

    // Provisioned but never seen: flagged.
    let html = admin().await.unwrap().text().await.unwrap();
    assert!(
        html.contains(MAC) && html.contains("Tidebreak Outfitters") && html.contains("never"),
        "{html}"
    );
    assert!(html.contains("1 silent"), "{html}");
    // The page keeps itself current: its script swaps in a fresh copy of the
    // device table, which is the part between these two marks.
    assert!(
        html.contains("<div id=\"devices\">") && html.contains("id=\"live\"") && html.contains("<script>"),
        "{html}"
    );
    let table = html
        .split("<div id=\"devices\">")
        .nth(1)
        .unwrap()
        .split("<script>")
        .next()
        .unwrap();
    assert!(
        table.contains(MAC) && table.contains("1 silent"),
        "the table is inside the part that is replaced"
    );

    server.wake(&token, "timer", None, "0.2.0").await;
    let html = admin().await.unwrap().text().await.unwrap();
    assert!(
        html.contains("78% (3984 mV)") && html.contains("-61 dBm") && html.contains("0.2.0"),
        "{html}"
    );
    assert!(
        html.contains("late_orders") && html.contains("0 silent") && html.contains("just now"),
        "{html}"
    );

    // Three hours later with no check-in, and the same on the command line.
    server
        .clock
        .set(seed::now(chrono_tz::America::New_York) + Duration::hours(3));
    let html = admin().await.unwrap().text().await.unwrap();
    assert!(
        html.contains("1 silent") && html.contains("3 h ago"),
        "{html}"
    );
    let status = cli::run(&server.state, &["status".into()]).await.unwrap();
    assert!(
        status.contains("(SILENT)") && status.contains(MAC),
        "{status}"
    );

    // The bearer header works too. With no admin token set there is no page.
    let by_header = server
        .http
        .get(format!("{}/admin", server.base))
        .bearer_auth("admin-test-token")
        .send()
        .await
        .unwrap();
    assert_eq!(by_header.status(), 200);
    let mut config = Config::for_tests();
    config.admin_token = None;
    let closed = Server::start(config, true).await;
    assert_eq!(
        closed
            .http
            .get(format!("{}/admin?token=", closed.base))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
}

#[tokio::test]
async fn signing_in_to_the_admin_page() {
    let server = Server::start(Config::for_tests(), true).await;
    server.register_unit().await;
    let get = |path: &'static str, cookie: Option<String>| {
        let mut request = server.http.get(format!("{}{path}", server.base));
        if let Some(cookie) = cookie {
            request = request.header("Cookie", cookie);
        }
        request.send()
    };
    let sign_in_with = |token: &'static str| {
        server
            .http
            .post(format!("{}/admin/login", server.base))
            .form(&[("token", token)])
            .send()
    };

    // Not signed in: sent to the sign-in page, which is one password box.
    let r = get("/admin", None).await.unwrap();
    assert_eq!(
        (r.status().as_u16(), header(&r, "location")),
        (303, "/admin/login")
    );
    let page = get("/admin/login", None).await.unwrap();
    assert_eq!(page.status(), 200);
    assert_eq!(header(&page, "cache-control"), "no-store");
    let html = page.text().await.unwrap();
    assert!(
        html.contains("id=\"signin\"") && html.contains("type=\"password\"") && html.contains("name=\"token\""),
        "{html}"
    );
    assert_eq!(html.matches("<input").count(), 1, "one box: {html}");
    assert!(
        !html.contains(MAC),
        "nothing about devices before signing in"
    );

    // The token in the address no longer opens the page.
    let r = get("/admin?token=admin-test-token", None).await.unwrap();
    assert_eq!(
        (r.status().as_u16(), header(&r, "location")),
        (303, "/admin/login")
    );

    // A wrong token: told so, no cookie.
    let r = sign_in_with("not-the-token").await.unwrap();
    assert_eq!(r.status(), 401);
    assert!(r.headers().get("set-cookie").is_none());
    assert!(
        r.text()
            .await
            .unwrap()
            .contains("That is not the admin token.")
    );

    // The right token: a cookie scripts cannot read, kept to /admin, for a week.
    let r = sign_in_with("admin-test-token").await.unwrap();
    assert_eq!(
        (r.status().as_u16(), header(&r, "location")),
        (303, "/admin")
    );
    let set = header(&r, "set-cookie").to_string();
    for part in [
        "pulseboard_admin=",
        "Path=/admin",
        "HttpOnly",
        "SameSite=Lax",
        "Secure",
        "Max-Age=604800",
    ] {
        assert!(set.contains(part), "{part} missing from {set}");
    }
    assert!(
        !set.contains("admin-test-token"),
        "the cookie is not the token"
    );
    let cookie = set.split(';').next().unwrap().to_string();

    // Signed in: the page, with a way out. The sign-in page sends you on.
    let r = get("/admin", Some(cookie.clone())).await.unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(header(&r, "cache-control"), "no-store");
    let html = r.text().await.unwrap();
    assert!(
        html.contains(MAC) && html.contains("action=\"/admin/logout\""),
        "{html}"
    );
    let r = get("/admin/login", Some(cookie.clone())).await.unwrap();
    assert_eq!(
        (r.status().as_u16(), header(&r, "location")),
        (303, "/admin")
    );
    // Other cookies beside ours do not confuse it; a made-up value does not work.
    let r = get("/admin", Some(format!("theme=dark; {cookie}; other=1")))
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let r = get("/admin", Some("pulseboard_admin=made-up".into()))
        .await
        .unwrap();
    assert_eq!(r.status(), 303);

    // The cookie does not register devices: that takes the token itself.
    let r = server
        .http
        .post(format!("{}/admin/devices", server.base))
        .header("Cookie", &cookie)
        .json(&serde_json::json!({ "device_id": "AA:BB:CC:DD:EE:09", "shop": SHOP }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 401);
    // A tool can still read the page with the token in a header.
    let r = server
        .http
        .get(format!("{}/admin", server.base))
        .header("Authorization", "Bearer admin-test-token")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);

    // A week later the sign-in has run out.
    server
        .clock
        .set(seed::now(chrono_tz::America::New_York) + Duration::days(6));
    assert_eq!(
        get("/admin", Some(cookie.clone())).await.unwrap().status(),
        200
    );
    server
        .clock
        .set(seed::now(chrono_tz::America::New_York) + Duration::days(7));
    assert_eq!(
        get("/admin", Some(cookie.clone())).await.unwrap().status(),
        303
    );

    // Signing out ends the session and takes the cookie back.
    server.clock.set(seed::now(chrono_tz::America::New_York));
    let cookie = server.sign_in().await;
    assert_eq!(
        get("/admin", Some(cookie.clone())).await.unwrap().status(),
        200
    );
    let r = server
        .http
        .post(format!("{}/admin/logout", server.base))
        .header("Cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(
        (r.status().as_u16(), header(&r, "location")),
        (303, "/admin/login")
    );
    assert!(header(&r, "set-cookie").contains("Max-Age=0"));
    assert_eq!(get("/admin", Some(cookie)).await.unwrap().status(), 303);

    // With no admin token set there is no sign-in page either.
    let mut config = Config::for_tests();
    config.admin_token = None;
    let closed = Server::start(config, true).await;
    for path in ["/admin", "/admin/login"] {
        let r = closed
            .http
            .get(format!("{}{path}", closed.base))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 404, "{path}");
    }
}

#[tokio::test]
async fn the_admin_commands_cover_a_units_whole_life() {
    let server = Server::start(Config::for_tests(), true).await;
    let run = |args: &[&str]| {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let state = server.state.clone();
        async move { cli::run(&state, &args).await }
    };

    // A shop's name is typed with quotes or without: here, without.
    let out = run(&[
        "shop",
        "add",
        "Second",
        "Shop",
        "--timezone",
        "Australia/Sydney",
        "--currency",
        "AUD",
    ])
    .await
    .unwrap();
    assert_eq!(out, "Added Second Shop, Australia/Sydney, AUD.\n");
    assert!(
        run(&["shop", "add", "Third"])
            .await
            .unwrap_err()
            .to_string()
            .contains("--timezone")
    );
    // No two shops share a name, whatever its capitals.
    assert!(
        run(&[
            "shop",
            "add",
            "second shop",
            "--timezone",
            "UTC",
            "--currency",
            "USD"
        ])
        .await
        .unwrap_err()
        .to_string()
        .contains("already a shop called Second Shop")
    );
    // The command as it was when a shop had a domain says what changed.
    assert!(
        run(&[
            "shop",
            "add",
            "third.myshopify.com",
            "--name",
            "Third",
            "--timezone",
            "UTC",
            "--currency",
            "USD"
        ])
        .await
        .unwrap_err()
        .to_string()
        .contains("shop add <name>")
    );
    let out = run(&[
        "shop",
        "edit",
        "second shop",
        "--currency",
        "NZD",
        "--rollout",
        "on",
    ])
    .await
    .unwrap();
    assert!(
        out.starts_with("Second Shop, ") && out.contains("NZD") && out.contains("rollout on"),
        "{out}"
    );
    let out = run(&["shop", "list"]).await.unwrap();
    assert!(
        out.contains("Second Shop  Australia/Sydney  NZD  0 devices") && out.contains("Tidebreak Outfitters  America/New_York  USD  0 devices") && !out.contains("myshopify"),
        "{out}"
    );

    // Register two units for the first shop. Each prints its token once.
    let out = run(&["device", "register", "aa:bb:cc:dd:ee:01", SHOP])
        .await
        .unwrap();
    assert!(
        out.starts_with("Registered AA:BB:CC:DD:EE:01 for Tidebreak Outfitters") && out.contains("tools/provision.py") && !out.contains("registered before"),
        "{out}"
    );
    let first = token_in(&out);
    let out = run(&["device", "register", "AA:BB:CC:DD:EE:02", SHOP])
        .await
        .unwrap();
    let second = token_in(&out);
    assert_ne!(first, second);
    // A unit needs a real ID and a shop that exists.
    assert!(
        run(&["device", "register", "AA:BB:CC:DD:EE:03"])
            .await
            .unwrap_err()
            .to_string()
            .contains("<shop name>")
    );
    assert!(
        run(&["device", "register", "AA:BB:CC:DD:EE:03", "Nobody"])
            .await
            .unwrap_err()
            .to_string()
            .contains("no shop called Nobody")
    );
    assert!(
        run(&["device", "register", "K7Q-2MX", SHOP])
            .await
            .unwrap_err()
            .to_string()
            .contains("not a device ID")
    );
    let out = run(&["shop", "list"]).await.unwrap();
    assert!(out.contains("2 devices"), "{out}");

    // The database holds hashes, never the tokens.
    let (stored,): (String,) = sqlx::query_as("SELECT group_concat(token_hash) FROM devices")
        .fetch_one(&server.state.db)
        .await
        .unwrap();
    assert!(!stored.contains(&first) && !stored.contains(&second));

    // Unit 02 moves to the second shop and keeps its token.
    let out = run(&["device", "assign", "AA:BB:CC:DD:EE:02", "Second Shop"])
        .await
        .unwrap();
    assert!(out.contains("now shows Second Shop"), "{out}");
    assert_eq!(
        server.wake(&second, "boot", None, "0.4.0").await.status(),
        200
    );
    run(&["device", "assign", "AA:BB:CC:DD:EE:02", SHOP])
        .await
        .unwrap();

    // Unit 01 breaks; unit 02 takes its place in the same shop.
    let out = run(&["device", "swap", "AA:BB:CC:DD:EE:01", "aa-bb-cc-dd-ee-02"])
        .await
        .unwrap();
    assert!(out.contains("takes over"), "{out}");
    let out = run(&["device", "list"]).await.unwrap();
    assert!(
        out.contains("AA:BB:CC:DD:EE:01  revoked") && out.contains(&format!("AA:BB:CC:DD:EE:02  registered  {SHOP}")),
        "{out}"
    );
    let out = run(&["device", "rollout", "AA:BB:CC:DD:EE:02", "on"])
        .await
        .unwrap();
    assert!(out.contains("rollout is on"), "{out}");

    assert!(
        run(&["device", "assign", "AA:BB:CC:DD:EE:99", SHOP])
            .await
            .unwrap_err()
            .to_string()
            .contains("no device")
    );
    assert!(
        run(&["frobnicate"])
            .await
            .unwrap_err()
            .to_string()
            .contains("unrecognized subcommand 'frobnicate'")
    );
    // The broken unit can be put back into service by registering it again.
    assert!(
        run(&["device", "assign", "AA:BB:CC:DD:EE:01", SHOP])
            .await
            .unwrap_err()
            .to_string()
            .contains("Register it again")
    );
    let out = run(&["device", "register", "AA:BB:CC:DD:EE:01", SHOP])
        .await
        .unwrap();
    assert!(
        !out.contains("registered before"),
        "a revoked record is not replaced: {out}"
    );
    let out = run(&["device", "list"]).await.unwrap();
    assert_eq!(
        out.matches("AA:BB:CC:DD:EE:01").count(),
        1,
        "a unit is listed once: {out}"
    );
    assert!(!out.contains("revoked"), "{out}");

    // A revoked unit can be taken off the list. A registered one cannot.
    assert!(
        run(&["device", "remove", "AA:BB:CC:DD:EE:01"])
            .await
            .unwrap_err()
            .to_string()
            .contains("still registered")
    );
    run(&["device", "revoke", "AA:BB:CC:DD:EE:01"])
        .await
        .unwrap();
    let out = run(&["device", "remove", "aa-bb-cc-dd-ee-01"])
        .await
        .unwrap();
    assert!(out.contains("AA:BB:CC:DD:EE:01 is removed"), "{out}");
    let out = run(&["device", "list"]).await.unwrap();
    assert!(
        !out.contains("AA:BB:CC:DD:EE:01") && out.contains("AA:BB:CC:DD:EE:02  registered"),
        "{out}"
    );
    let help = run(&["help"]).await.unwrap();
    assert!(
        help.contains("device register") && !help.contains("import-factory"),
        "{help}"
    );
    for gone in ["import-factory", "import_factory"] {
        assert!(run(&[gone, "x.csv"]).await.is_err());
    }
}

#[tokio::test]
async fn previews_write_every_screen_and_a_contact_sheet() {
    let server = Server::start(Config::for_tests(), true).await;
    let dir = std::env::temp_dir().join(format!("pulseboard-previews-{}", std::process::id()));
    let out = cli::run(
        &server.state,
        &[
            "render-previews".into(),
            "--out".into(),
            dir.to_str().unwrap().into(),
        ],
    )
    .await
    .unwrap();
    // 10 screens, 3 status screens and the sheet.
    assert!(out.contains("14 files"), "{out}");
    for kind in ScreenKind::ALL {
        let path = dir.join(format!("{:02}_{}.png", kind.number(), kind.key()));
        let screen = pulseboardserver::render::png::decode(&std::fs::read(&path).unwrap()).unwrap();
        // The previews are the approved renders: same numbers, same pixels.
        let golden = std::fs::read(format!(
            "{}/tests/golden/{:02}_{}.png",
            env!("CARGO_MANIFEST_DIR"),
            kind.number(),
            kind.key()
        ))
        .unwrap();
        assert_eq!(
            screen.to_vec(),
            pulseboardserver::render::png::decode(&golden)
                .unwrap()
                .to_vec(),
            "{kind:?}"
        );
    }
    assert!(dir.join("contact_sheet.png").exists() && dir.join("status_hello.png").exists());

    // For a real shop: what its device would get, in its own order.
    let shop_dir = dir.join("shop");
    let out = cli::run(
        &server.state,
        &[
            "render-previews".into(),
            "--shop".into(),
            SHOP.into(),
            "--out".into(),
            shop_dir.to_str().unwrap().into(),
        ],
    )
    .await
    .unwrap();
    assert!(out.contains("12 files"), "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}

// The UPDATED time in the footer. A shop's own numbers say when the
// warehouse last rebuilt them. The example store's numbers are one fixed
// moment and are never rebuilt, so a device on example data is told when
// its screens were fetched instead: a time that moves.
#[tokio::test]
async fn example_data_says_when_it_was_fetched() {
    // The screens a device should hold, each with this UPDATED time.
    async fn held(server: &Server, updated: &str) -> Vec<u8> {
        let shop = server.shop().await;
        let settings = shops::settings(&server.state.db, shop.id).await.unwrap();
        let frame = Frame {
            store: Some(shop.name.clone()),
            updated: updated.into(),
        };
        let mut all = Vec::new();
        for kind in settings.screens.iter().take(5) {
            let snapshot = store::snapshot(&server.state.db, shop.id, *kind)
                .await
                .unwrap()
                .unwrap();
            all.extend(screens::render(&snapshot.data, &frame, &settings.thresholds).into_screen());
        }
        all
    }

    for example in [true, false] {
        let server = Server::start(Config::for_tests(), example).await;
        let token = server.register_unit().await;
        // The first wake is the Hello screen. The next brings the screens.
        let r = server.fetch(&token, "boot", None, Some(8), None).await;
        assert_eq!(r.status(), 200);

        // The server's clock reads 14:30, which is also the moment the
        // example numbers are for. Either way the footer says 14:30.
        let r = server.fetch(&token, "timer", None, Some(8), Some(0)).await;
        assert_eq!(r.status(), 200);
        let etag = header(&r, "etag").to_string();
        let batch = r.bytes().await.unwrap();
        assert_eq!(batch.len(), 75_000);
        assert!(
            batch.to_vec() == held(&server, "14:30").await,
            "example {example}: at 14:30"
        );

        // Fifty minutes later the device comes back for fresh numbers.
        server
            .clock
            .set(seed::now(chrono_tz::America::New_York) + Duration::minutes(50));
        let r = server
            .fetch(&token, "timer", Some(&etag), Some(8), Some(0))
            .await;
        if example {
            // Example data: the same numbers, drawn again, and every one of
            // the five says 15:20.
            assert_eq!(r.status(), 200);
            let batch = r.bytes().await.unwrap();
            assert!(
                batch.to_vec() == held(&server, "15:20").await,
                "example data at 15:20"
            );
            assert!(batch.to_vec() != held(&server, "14:30").await);
        } else {
            // A shop's own numbers have not been rebuilt since 14:30, so
            // there is nothing new to send.
            assert_eq!(r.status(), 304);
        }
    }
}
