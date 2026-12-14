# Pulseboard server

The server behind the Pulseboard desk display. A device wakes about every ten
minutes and asks for one finished picture. The server works out the shop's
numbers, draws the screen, and hands over 15,000 bytes.

```
device ──GET /devices/screen──▶ server ──▶ snapshot of the shop's numbers ──▶ draw ──▶ 15,000 bytes
                                  ▲
        warehouse, Meta, Google, Shopify ── refreshed in the background
```

The device never talks to Shopify, Gorgias, Meta or Google, and holds no key
but its own token. The contract between the two is
[`../pulseboardfirmware/PROTOCOL.md`](../pulseboardfirmware/PROTOCOL.md).

**Every shop shows example data for now.** The connection to the Upcroft
warehouse is not built. The example store's numbers come from the same SQL
the real warehouse will run, over a small example database. Screens say
EXAMPLE DATA in the footer until that changes.

## Try it on a NOTE 4

You need the device on firmware 0.2.0 or later and a Mac on the same Wi-Fi.

1. Start the server so the device can reach it:

   ```bash
   cd source/pulseboardserver
   PULSEBOARD_BIND=0.0.0.0:8080 cargo run
   ```

2. Find the Mac's address: `ipconfig getifaddr en0`, for example `192.168.1.23`.

3. Point the device at `http://192.168.1.23:8080`. Either hold OK for 5
   seconds, join `Pulseboard-XXXX`, and set it under **Advanced → Server
   address**; or build the firmware with the "always use a fixed server
   address" development option.

4. The device registers itself and is linked to a built-in example shop. It
   shows **Hello, Example Store** for a minute, then **Late orders**. Press
   DOWN for the next screen. There are ten.

   A device that remembers a token from another server gets one refusal
   first. It registers again at its next wake-up, a minute later. Press OK to
   skip the wait.

To see all twelve screens, add the example ad and Shopify connections once
the device has registered (that is when the example shop is made). They are
stored encrypted, so a master key is needed. Stop the server, then:

```bash
export PULSEBOARD_MASTER_KEY=$(openssl rand -hex 32)     # keep using this value
cargo run -- shop example-connections example-store.myshopify.com
PULSEBOARD_BIND=0.0.0.0:8080 cargo run
```

The database is `pulseboard.db` in the folder you run from. Delete it to
start again.

## Look at the screens without a device

```bash
cargo run -- render-previews            # the example store, into previews/
open previews/contact_sheet.png
```

`--shop <domain>` draws a real shop's screens as its device would get them.
`--out <folder>` writes somewhere else.

## Commands

The server binary also runs the admin commands. They use the same database
file, so the running server sees a change at once.

```
pulseboardserver                         run the server
pulseboardserver shop add <domain> --name <name> --timezone <zone> --currency <code>
pulseboardserver shop edit <domain> [--name] [--timezone] [--currency] [--rollout on|off]
pulseboardserver shop list
pulseboardserver shop example-connections <domain> [off]
pulseboardserver import-factory <factory_records.csv>
pulseboardserver device list
pulseboardserver device assign <device> <shop domain>
pulseboardserver device swap <old device> <new device>
pulseboardserver device revoke <device>
pulseboardserver device rollout <device> on|off
pulseboardserver settings-link <shop domain> [--revoke]
pulseboardserver status
pulseboardserver render-previews [--shop <domain>] [--out <folder>]
pulseboardserver backup <file>
```

With `cargo`, put the command after `--`: `cargo run -- shop list`.

A device is named by its ID (`AA:BB:CC:DD:EE:FF`) or, for a development unit
that is not linked yet, the pair code on its screen.

[ONBOARDING.md](ONBOARDING.md) is the checklist for a new shop.
[DEPLOY.md](DEPLOY.md) has the production setup.

## Settings

Read from the environment at start. None is needed to run on your desk.

| Variable | Default | What it is |
|---|---|---|
| `PULSEBOARD_BIND` | `127.0.0.1:8080` | Address to listen on. Use `0.0.0.0:8080` so a device can reach it. |
| `PULSEBOARD_DB` | `pulseboard.db` | The SQLite file. |
| `PULSEBOARD_MASTER_KEY` | none | 64 hex characters. Encrypts stored credentials. Needed to connect any account. |
| `PULSEBOARD_PUBLIC_URL` | `http://<bind>` | How the outside reaches the server. Used in settings links, OAuth and firmware addresses. |
| `PULSEBOARD_ADMIN_TOKEN` | none | Password for `/admin`. Unset means no admin page. |
| `PULSEBOARD_ALLOW_REGISTRATION` | `1` | Let development units register themselves. **`0` in production.** |
| `PULSEBOARD_DEV_SHOP` | the example shop | The shop a development unit is linked to when it registers. A shop's domain, or `none` to show a pair code instead. |
| `PULSEBOARD_REFRESH_SECONDS` | `600` | How long a device sleeps between updates. |
| `PULSEBOARD_FIRMWARE_DIR` | `firmware` | Folder of firmware images for over-the-air updates. |
| `META_APP_ID`, `META_APP_SECRET` | none | Lets shops connect Meta Ads. |
| `GOOGLE_ADS_CLIENT_ID`, `GOOGLE_ADS_CLIENT_SECRET` | none | Lets shops connect Google Ads. |
| `SHOPIFY_API_KEY`, `SHOPIFY_API_SECRET` | none | Lets shops connect Shopify, for conversion. |
| `RUST_LOG` | `info` | Log detail. `info,tower_http=debug` shows every request. |

## The screens

A new shop sees Late orders, Where is it? and Response first: the three an
owner cannot get from their phone. DOWN steps through the list. The timer
keeps the current screen. Each shop can choose and reorder its screens.

| # | Screen | Shows | Rule |
|---|---|---|---|
| 1 | Sales today | Sales so far against the same weekday last week to the same time, hour by hour, and where the day is heading | |
| 2 | Late orders | Paid orders not shipped within the handling time, by how long they have waited; waiting, shipped and due today; the oldest | Late = paid, unshipped and older than the shop's handling time (default 2 days) |
| 3 | Where is it? | "Where is my order?" tickets today and for 7 days; how many are unanswered | A ticket counts if it has one of the shop's tags for it, or its subject asks |
| 4 | Response | Median time to a first reply; open tickets waiting, by wait; share answered within the hour | Clock time. The median is over first replies sent today. A ticket unanswered after an hour counts against the share |
| 5 | Refunds | Share of orders refunded over 7 days; items refunded most; amount and share of sales | |
| 6 | This week | Sales per day for the last 7 complete days against the 7 before | |
| 7 | Best sellers | Top 5 products by units over 7 days, with the biggest rise and drop | |
| 8 | Customers | Share of orders from returning customers, per day | Returning = has ordered before, by Shopify's lifetime order count. Guest checkouts count as new |
| 9 | Satisfaction | Gorgias support ratings over 7 days, by stars; the top complaint on low ratings | Support ratings only, no product reviews |
| 10 | Topics | The tags on the most tickets over 7 days | A ticket with two tags counts under each |
| 11 | Ad return | Sales per 1 of ad spend, across Meta and Google together | All Shopify sales ÷ all ad spend, same days. Shown once an ad account is connected |
| 12 | Conversion | Share of store visits that end in an order, today | From Shopify's own analytics. Shown once Shopify is connected |

Rules that hold on every screen:

- **Sales means order totals, with tax and shipping.** That is Shopify's
  `total_price`. It is higher than the "net sales" figure in Shopify's own
  reports. Voided orders are left out. Every screen uses the same definition.
- **"Today" is the store's local day**, in the time zone we set for the shop.
- **UPDATED shows when the data was built**, in the store's time, not when
  the screen was drawn.
- **The footer names the store**, so a box in the wrong shop is obvious.
  Example data says EXAMPLE DATA instead.
- **Quiet when fine, loud when not.** A screen past the shop's limit (more
  than 10 late orders, a first reply slower than 2 hours) turns its header
  black.

The server also sends a few screens of its own: **Hello, \<store\>** on a
unit's first wake, **Data delayed** when the numbers are more than 3 hours
old, **Almost ready** before the first numbers exist, and **Not linked to a
shop** for a development unit with a pair code.

## Where the numbers come from

- **The warehouse** (Shopify and Gorgias tables): queried with fixed SQL
  through one trait, `data::warehouse::Warehouse`. The only implementation
  is `FixtureWarehouse`, the example data. A real Upcroft connection is a
  second implementation of that trait. Nothing else changes.
- **Each metric's SQL is its own file** in `src/metrics/sql/`. The SQL has no
  date arithmetic: every boundary (the store's midnight, seven days back, the
  same time last week) is worked out in Rust and passed in.
- **Ad spend**: Meta Marketing API and Google Ads API, per day.
- **Sessions and conversion**: Shopify's `shopifyqlQuery`.

A background task per shop checks the warehouse every 5 minutes and works the
screens out again only when it has rebuilt. Ad spend and sessions are fetched
every 30 minutes. If a fetch fails, the last good numbers stay.

The numbers behind each screen are saved as a snapshot. A device request only
reads a snapshot and draws. It never waits on anything outside.

## Code map

| Path | What it does |
|---|---|
| `src/main.rs`, `src/cli.rs` | Start the server, or run one admin command |
| `src/config.rs`, `src/state.rs` | Settings from the environment; what every handler shares |
| `src/db/` | The SQLite tables: shops, devices, check-ins, credentials, snapshots |
| `migrations/` | The schema. Add new files; never edit old ones |
| `src/http/screen.rs` | `GET /devices/screen`: the device's one request |
| `src/http/register.rs`, `firmware.rs` | Development registration; firmware downloads |
| `src/http/admin.rs` | `/admin`: one row per device |
| `src/http/settings.rs`, `oauth.rs` | The owner's settings page and account connections |
| `src/show.rs` | Which screen a device gets, and drawing it from a snapshot |
| `src/sleep.rs`, `src/ota.rs` | Quiet hours; firmware rollouts |
| `src/refresher.rs` | The background refresh |
| `src/data/warehouse.rs` | The warehouse trait |
| `src/data/fixture/` | The example warehouse and how its rows are generated |
| `src/data/meta.rs`, `google_ads.rs`, `shopify.rs` | One provider each |
| `src/metrics/` | One struct per screen, and how it is worked out; `sql/` holds the queries |
| `src/render/` | Canvas, fonts, the shared frame, one renderer per screen |
| `src/crypto.rs`, `src/token.rs` | Credential encryption; device tokens and their hashes |
| `tools/bake_fonts.py` | Makes `src/render/fonts.bin` from the TTFs in `assets/fonts/` |
| `tests/designs/` | The designed screens, as PNGs |
| `tests/golden/` | The approved renders |

## Tests

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

- `tests/e2e.rs` runs a fake device, a fake owner and the admin commands
  against a live server on `127.0.0.1`.
- `tests/connectors.rs` runs the Meta, Google and Shopify connectors against
  local mocks. Nothing leaves the machine.
- `tests/golden.rs` compares every render with its design in
  `tests/designs/` and with the approved render in `tests/golden/`.
- `tests/no_secrets.rs` reads every file git would commit, here and in the
  firmware, and fails on anything shaped like a live key.
- The metrics tests check that the example warehouse gives exactly the
  example numbers: $3,880 against $3,480, 12 late orders, 186 waiting to
  ship, 14 "where is my order?" tickets.

After changing a screen on purpose, look at the new render, then approve it:

```bash
PULSEBOARD_UPDATE_GOLDEN=1 cargo test --test golden
```

### Comparing with the designs

Text is pixel-exact. Charts are redrawn from numbers read off the designs, so
a few hundred pixels along their lines differ; one constant in
`tests/golden.rs` bounds that.

The eight design PNGs are older than some screens. Where the warehouse cannot
supply what a design showed (why orders are late, stuck parcels, return
reasons, stock), the screen shows something it can. Those parts are listed in
`tests/golden.rs` and left out of the comparison. Everything else on those
screens still has to match. This week, Satisfaction, Topics, Ad return and
Conversion have no design PNG: they follow the same layout.

## Fonts

The designs use Liberation Sans and DejaVu Sans Mono with no smoothing.
`tools/bake_fonts.py` draws every glyph once with Pillow and writes
`src/render/fonts.bin`. The server draws text from that table: there is no
font library at run time, and its text matches the designs pixel for pixel.
The script checks its own output against Pillow before writing.

Run it only to add a size or a character:

```bash
pip install pillow
python3 tools/bake_fonts.py
```

The fonts and their licences (SIL Open Font License for Liberation, the
Bitstream Vera licence for DejaVu) are in `assets/fonts/`.

## Not built yet

- **The Upcroft connection.** Everything about that API is undecided. The
  `Warehouse` trait is the one place it plugs in.
- **Importing a shop's real data.** Until the above, real ad spend or
  sessions would be set against example sales, so connect real accounts only
  to test the connection itself.
- **Approvals.** Meta App Review, Google Ads API access and Shopify's
  protected-data approval have not been applied for. The connectors are
  tested against mocks only.
- Billing, product reviews, stock levels ("Running low"), the "why" button.
