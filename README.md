# Pulseboard server

The server behind the Pulseboard desk display. About every fifty minutes a
device asks for its five finished pictures. The server works out the shop's
numbers, draws the screens, and hands over 15,000 bytes each. The device
then shows them one by one, ten minutes each, round and round, without
connecting.

```
device ──GET /devices/screens──▶ server ──▶ snapshot of the shop's numbers ──▶ draw ──▶ 5 × 15,000 bytes
                                  ▲
                   the warehouse ── checked in the background
```

Every number comes from the Upcroft warehouse, which already holds each
shop's Shopify and Gorgias data. Neither the device nor the server talks to
Shopify or Gorgias. The device holds no key but its own token. The contract
between the two is
[`../pulseboardfirmware/PROTOCOL.md`](../pulseboardfirmware/PROTOCOL.md).

**Every shop shows example data for now.** The connection to the Upcroft
warehouse is not built. The example store's numbers come from the same SQL
the real warehouse will run, over a small example database. Screens say
EXAMPLE DATA in the footer until that changes.

## Devices are registered by us

A device never registers itself. Before a unit ships, we register it with
one business, which makes its token, and write that token onto the device.
A device with no token shows **Not registered** and its ID. A device whose
token the server does not accept shows **Needs our help**.

There are two ways to register. Both need the shop to exist first
(`shop add`).

- **At the bench, in one step.** `tools/provision.py` in the firmware
  project reads the device's ID, asks this server to register it, and writes
  the token and the firmware onto the device. It needs
  `PULSEBOARD_ADMIN_TOKEN` set here and given to the tool.
- **By hand.** `pulseboardserver device register <device ID> <shop domain>`
  prints the token once. Pass it to `provision.py --token`, or to a bench
  build's "fixed device token" option.

The server keeps only a hash of the token. It cannot show it again.
Registering a device a second time gives it a new token and stops the old
one working. The unit is still listed once, and keeps its check-in history.

## Try it on a NOTE 4

You need the device on firmware 0.4.0 or later and a Mac on the same Wi-Fi.

1. Add a shop, then start the server so the device can reach it:

   ```bash
   cd source/pulseboardserver
   cargo run -- shop add example-store.myshopify.com \
       --name "Example Store" --timezone Australia/Sydney --currency AUD
   PULSEBOARD_BIND=0.0.0.0:8080 cargo run
   ```

2. Find the Mac's address: `ipconfig getifaddr en0`, for example `192.168.1.23`.

3. Register the device. Its ID is on its **Not registered** screen and in
   the first line of its log. In a second terminal:

   ```bash
   cargo run -- device register AA:BB:CC:DD:EE:FF example-store.myshopify.com
   ```

   Copy the token it prints. It is shown once.

4. Give the device the server's address and the token. For a bench build,
   turn on two development options in `idf.py menuconfig` → Pulseboard:
   "always use a fixed server address" (`http://192.168.1.23:8080`) and "use
   a fixed device token" (the token). Then `idf.py flash`.

   For a release image, use `tools/provision.py` in the firmware project
   with `--server http://192.168.1.23:8080 --token <the token> --no-ship`.

5. The device shows **Hello, Example Store** for a minute, then **Sales
   today**. Press DOWN (the bottom side button) for the next screen and UP
   (the top one) to go back. The device holds the first five of the shop's
   ten.

Quiet hours are on for a new shop. A device that asks between 22:00 and
07:00, shop time, is told to sleep until morning. For bench work at night,
turn them off on the shop's settings page (`cargo run -- settings-link
example-store.myshopify.com`).

If the database is deleted, the server no longer knows the device: it shows
**Needs our help**. Register it again and give it the new token.

The database is `pulseboard.db` in the folder you run from.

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
pulseboardserver device register <device> <shop domain>
pulseboardserver device list
pulseboardserver device assign <device> <shop domain>
pulseboardserver device swap <old device> <new device>
pulseboardserver device revoke <device>
pulseboardserver device remove <device>
pulseboardserver device rollout <device> on|off
pulseboardserver settings-link <shop domain> [--revoke]
pulseboardserver status
pulseboardserver render-previews [--shop <domain>] [--out <folder>]
pulseboardserver backup <file>
```

With `cargo`, put the command after `--`: `cargo run -- shop list`.

A device is named by its ID, like `AA:BB:CC:DD:EE:FF`. `device register`
makes a unit's token; `device assign` moves a registered unit to another
shop and keeps its token.

[ONBOARDING.md](ONBOARDING.md) is the checklist for a new shop.
[DEPLOY.md](DEPLOY.md) has the production setup.
[DEBUGGING.md](DEBUGGING.md) lists every debug setting for the server and the
device, and what the usual symptoms mean.

## The admin page

`/admin` has one row per device: its shop, last check-in, battery, signal,
firmware and current screen. It flags a device that has been silent for over
2 hours or is under 20% battery, and updates itself every 30 seconds.

To open it, sign in with the admin token (`PULSEBOARD_ADMIN_TOKEN`). The
sign-in page has one box. A sign-in lasts a week, "Sign out" ends it, and
changing the token signs everyone out. The token is never part of the
address. With no token set there is no admin page.

A tool sends the token in an `Authorization: Bearer` header instead. That is
how `tools/provision.py` registers devices.

## Settings

Read from the environment at start. None is needed to run on your desk.

| Variable | Default | What it is |
|---|---|---|
| `PULSEBOARD_BIND` | `127.0.0.1:8080` | Address to listen on. Use `0.0.0.0:8080` so a device can reach it. |
| `PULSEBOARD_DB` | `pulseboard.db` | The SQLite file. |
| `PULSEBOARD_PUBLIC_URL` | `http://<bind>` | How the outside reaches the server. Used in settings links and firmware addresses. |
| `PULSEBOARD_ADMIN_TOKEN` | none | The password for signing in to `/admin`, and what `tools/provision.py` uses to register devices. Unset means neither works. |
| `PULSEBOARD_REFRESH_SECONDS` | `600` | How long a device sleeps between updates. |
| `PULSEBOARD_FIRMWARE_DIR` | `firmware` | Folder of firmware images for over-the-air updates. |
| `RUST_LOG` | `info` | Log detail. `info,tower_http=debug` shows every request. |

## The screens

A new shop's list is in the order of the table below. Each shop can choose
and reorder its screens on its settings page.

**The device shows the first five of the list**, and only those: Sales
today, Late orders, Where is it?, Response and Refunds for a new shop.
Screens after the fifth stay in the list and on the settings page, but are
not sent. "The first five" is a placeholder until the final screens are
chosen. It is one constant, `BATCH_SCREENS` in `src/http/screens.rs`.

**The device holds the five and steps through them by itself.** It shows
each for ten minutes and then the next, and after the fifth it starts again
with the first. DOWN, the bottom side button, shows the next one at once. UP,
the top one, goes back. None of this needs a connection: the server always
sends the same five in the same order, and the device keeps its own place.
A shop can switch the moving-on off on its settings page. Then one screen
stays up until a button is pressed. The device does the moving, so the
choice travels to it with the screens (`X-Rotate`).

**It comes back for fresh numbers about every fifty minutes**
(`X-Batch-Seconds`), or when OK is pressed, and stays on the screen it was
on. The price is age: every screen is drawn when the five are fetched, so a
screen can be up to fifty minutes old when it shows. Each screen's footer
says when its numbers are from.

Older firmware still works. 0.5.0 gets the same five and, after the fifth,
asks again and is told it already has them. Firmware before 0.5.0 fetches
one screen at a time, every ten minutes, and works through the whole list.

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

There is no ad screen. We have no source of ad spend for any shop, so the
server neither asks for it nor shows it.

There is no conversion screen. Store visits are not in the warehouse, and
the server does not go to Shopify for them.

Rules that hold on every screen:

- **Sales means order totals, with tax and shipping.** That is Shopify's
  `total_price`. It is higher than the "net sales" figure in Shopify's own
  reports. Voided orders are left out. Every screen uses the same definition.
- **"Today" is the store's local day**, in the time zone we set for the shop.
- **UPDATED shows when the data was built**, in the store's time, not when
  the screen was drawn.
- **The footer names the store**, so a box in the wrong shop is obvious.
  Example data says EXAMPLE DATA instead.
- **Every screen has a black header**: a black band across the top with the
  title and the big number in white, so it reads from across a room.
- **A screen past the shop's limit says so in words.** With more than 10
  late orders, or a first reply slower than 2 hours, the line under the
  title becomes "Over your limit of 10" or "Over your goal of 2h".

The server also sends a few screens of its own: **Hello, \<store\>** on a
unit's first wake, **Data delayed** when the numbers are more than 3 hours
old, and **Almost ready** before the first numbers exist.

## Where the numbers come from

- **The warehouse, and nothing else.** It holds each shop's Shopify and
  Gorgias tables. The server never asks Shopify or Gorgias itself, so a shop
  has no account to connect and the server keeps no login for one.
- **It is queried with fixed SQL through one trait**,
  `data::warehouse::Warehouse`. The only implementation is
  `FixtureWarehouse`, the example data. A real Upcroft connection is a
  second implementation of that trait. Nothing else changes.
- **Each metric's SQL is its own file** in `src/metrics/sql/`. The SQL has no
  date arithmetic: every boundary (the store's midnight, seven days back, the
  same time last week) is worked out in Rust and passed in.

A background task per shop checks the warehouse every 5 minutes and works the
screens out again only when it has rebuilt. If a fetch fails, the last good
numbers stay.

The numbers behind each screen are saved as a snapshot. A device request only
reads a snapshot and draws. It never waits on anything outside.

## Code map

| Path | What it does |
|---|---|
| `src/main.rs`, `src/cli.rs` | Start the server, or run one admin command |
| `src/config.rs`, `src/state.rs` | Settings from the environment; what every handler shares |
| `src/db/` | The SQLite tables: shops, devices, check-ins, snapshots, settings links |
| `migrations/` | The schema. Add new files; never edit old ones |
| `src/http/screens.rs` | `GET /devices/screens`: the device's one request, the shop's first five screens |
| `src/http/screen.rs` | `GET /devices/screen`: one screen at a time, for firmware before 0.5.0 |
| `src/registration.rs` | Registering a device with a shop: the one way a device gets a token |
| `src/http/firmware.rs` | Firmware downloads |
| `src/http/admin.rs` | `/admin`: one row per device; the open page updates itself every 30 seconds. Signing in and out (`/admin/login`, `/admin/logout`). `POST /admin/devices`: register a device, for the bench tool |
| `src/http/settings.rs` | The owner's settings page |
| `src/http/about.rs` | `/about`: the page anyone can read, with pictures of a few example screens. `/` sends a visitor there |
| `src/show.rs` | Which screen a device gets, and drawing it from a snapshot |
| `src/sleep.rs`, `src/ota.rs` | Quiet hours; firmware rollouts |
| `src/refresher.rs` | The background refresh |
| `src/data/warehouse.rs` | The warehouse trait |
| `src/data/fixture/` | The example warehouse and how its rows are generated |
| `src/metrics/` | One struct per screen, and how it is worked out; `sql/` holds the queries |
| `src/render/` | Canvas, fonts, the shared frame, one renderer per screen |
| `src/token.rs` | Device tokens and their hashes |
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
screens still has to match. This week, Satisfaction and Topics have no
design PNG: they follow the same layout.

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
- **Anything straight from Shopify.** A Conversion screen (store visits that
  end in an order) and the Shopify connection behind it were built and then
  removed on 16 Dec 2026: the server reads the Upcroft warehouse and nothing
  else. With them went the encrypted store for a shop's tokens and its
  master key. They are in the git history (up to commit `2da7253`).
- **Anything about ad spend.** An Ad return screen and Meta and Google Ads
  connectors were built and then removed on 14 Dec 2026, because there is no
  ad spend to read for any shop. They are in the git history (commit
  `0c90978`) if that changes.
- Billing, product reviews, stock levels ("Running low"), the "why" button.
