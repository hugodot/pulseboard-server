# Debugging Pulseboard

One page for both halves: every debug setting, where to look, and what the
usual symptoms mean. The device firmware is in `../pulseboardfirmware`; the
server is this folder.

## Start here: what you see, and what it usually is

| You see | Usual cause | Check |
|---|---|---|
| The device stopped checking in | **Quiet hours.** A new shop has them on, 22:00 to 07:00 in the shop's own time zone. The server tells the device to sleep until morning | The shop's time zone (`shop list`) against the clock. Fix the zone or turn quiet hours off, then press OK on the device |
| "Last check-in" is 40 minutes old | Normal since firmware 0.5.0. The device goes online about every 50 minutes, for fresh numbers, and shows its five screens in between from its own flash | The "Screen" column on `/admin` says `late_orders (2 of 5)`: where the device was at its last check-in. It has moved on since |
| `/admin` shows a different screen from the panel | `/admin` only knows the device's place as of its last check-in. The buttons and the timer move it on without telling the server | Not a fault. Press OK on the device and the two agree |
| UP (the top side button) does nothing | UP only works in the browsing window: the minute after the screen changed or a button was pressed. It cannot wake the device from deep sleep | Press DOWN first, then UP. If it still does nothing, see the log lines below |
| DOWN and UP do nothing, and one screen stays up | The device holds one screen: a notice ("Hello", "Data delayed", "Almost ready"), the night's screen in quiet hours, or a device set up before 0.5.0, which has nowhere to keep five | "Screen" on `/admin`. For the last, set the device up again with `tools/provision.py` |
| The device switches itself off about a minute after a screen change, on battery | The battery latch did not hold through light sleep (firmware 0.6.0's browsing window) | `board.cc`, `BoardInitEarly`. Set the browsing window to 0 to confirm |
| It checks in only now and then | **A phone hotspot.** A hotspot stops broadcasting when nothing is using it, so a device that slept for ten minutes cannot find it again | Which Wi-Fi the device is on. On a hotspot this is expected: it only checks in while the hotspot is awake |
| The screen stays the same all day | Screens that move on by themselves are switched off for the shop, or the device has a problem screen up | The switch under "Screens" on the shop's settings page; "Last check-in" on `/admin` |
| It checks in but the picture does not change | The server said "you already hold these" and the device kept its place: the shop's numbers have not been rebuilt since its last fetch | Not a fault. Press DOWN to move on |
| The UPDATED time in the footer is not the time now | It is not a clock. With a shop's own numbers it is when the warehouse last rebuilt them. With example data, whose numbers are a fixed moment and never rebuilt, it is when the device last fetched its screens, so it moves about every fifty minutes | "Last check-in" on `/admin`. On example data the two agree |
| A change on the server has no effect | The device only learns anything when it next asks. Nothing reaches it while it sleeps | Press OK on the device |
| "Not registered" on the panel | The device has no token: it was flashed without `tools/provision.py` | Register it (ONBOARDING.md, step 2) |
| "Needs our help" on the panel | The server refused the device's token: revoked, registered again since, or a database that does not know it | `device list`. Register it again |
| "Can't reach Pulseboard" | Three failed tries in a row: wrong server address, server down, or no internet on that Wi-Fi | `curl <server>/healthz`; the device's log |
| "No Wi-Fi" | Three failed joins in a row: wrong password, a 5 GHz-only network, or out of range | The device's log, "disconnected, reason" (below) |
| "Please charge me" | Battery under 3.35 V. It stops checking in until OK is pressed | Plug it in, press OK |
| `/admin` says "never" for a device | It is registered but has not been turned on, or cannot reach the server | The four rows above |
| `/admin` says "revoked" where the shop should be | That unit's token was stopped on purpose, with `device revoke` or `device swap`. It is a unit, not a shop | `device register` brings it back. `device remove` takes it off the list |
| `fly ssh console` says the machine is stopped | On Fly's free trial the machine stops 5 minutes after each start | `curl https://pulseboard-server.fly.dev/healthz`, then run it again |
| `/admin` asks you to sign in again | A sign-in lasts a week, and changing the admin token ends every sign-in | Sign in with the token |
| "Hello, \<store\>" does not come back | It shows once, on the first power-on after registering | Register the device again to see it again |

## The device

### Development options

`idf.py menuconfig` → **Pulseboard**. All are off by default, all are for the
bench, and a release build cannot contain any of them.

| Option | What it does | Says in the log |
|---|---|---|
| Stay awake instead of deep sleeping | Waits and restarts instead of sleeping, so USB stays connected and one `idf.py monitor` session shows every wake-up. Drains the battery fast | the build line, below |
| POST to a connection-test address | Skips the screen. Joins Wi-Fi and POSTs to an address every 10 seconds. Proves the device can reach your Mac. Turns stay-awake on too | `connection test <address>: HTTP 200` |
| Always join a fixed Wi-Fi network | Ignores the saved network and joins the one you type in. No setup page needed | `dev Wi-Fi: joined "<name>"` |
| Always use a fixed server address | Ignores the saved address and uses the one you type in, such as `http://<Mac's IP>:8080` | `dev server: <address>` |
| Use a fixed device token | Ignores the saved token and sends the one you type in. Get it from `device register` | `dev token: using the one from menuconfig` |

The Wi-Fi password and the token you type in live in `sdkconfig`, which is
not committed. Never commit or paste that file.

Every start logs what kind of build is running:

- `PULSEBOARD-RELEASE-BUILD`: made by `tools/build_release.sh`. The only kind
  `tools/provision.py` will put on a device.
- `PULSEBOARD-DEV-BUILD`: a development option is on.
- `PULSEBOARD-LOCAL-BUILD`: a plain `idf.py build` with no development option.

### Other firmware settings

Same menu. These are real settings, not debug ones.

| Setting | Default | Meaning |
|---|---|---|
| Default server address | `http://192.168.1.10:8080` | Used only when the device has no saved address |
| Seconds between wake-ups when the server does not say | 600 | The server normally says |
| Seconds the device stays lightly awake after any action (`PULSEBOARD_BROWSE_WINDOW_SECONDS`) | 60 | The browsing window. After a press, a timed change of screen, a fetch or power-on, the device waits this long in light sleep, where UP and DOWN work at once. 0 turns it off, and UP with it. **What it costs the battery is unmeasured**: about one minute in ten is spent in light sleep, not deep sleep. Check it with a USB power meter before quoting a battery life |
| Seconds the setup page stays open | 600 | |
| Low-battery voltage | 3350 mV | Below this it shows "Please charge me" |

### Reading the device's log

```bash
cd ../pulseboardfirmware
. ~/esp/esp-idf/export.sh
idf.py -p /dev/cu.usbmodemXXXX monitor      # Ctrl+] to quit
```

A normal build drops off USB when it sleeps, deeply or lightly, so it is
gone within a second of a screen being drawn. Use a stay-awake build to
watch more than one wake-up. In that build the browsing window waits awake,
so its lines show.

| Line | Meaning |
|---|---|
| `wake: <why>, device AA:BB:…` | Why it woke, and the device's ID. `timer`, `boot`, `button_refresh` (OK) or `button_next` (DOWN). After OK in the browsing window, and when a screen's time ran out during it, the firmware starts again from the top: that shows as `button_refresh` or `timer` too |
| `battery 3984 mV (78%)` | Add `, charging` when on USB |
| `connecting to "<name>"` then `got IP …` | Wi-Fi worked |
| `disconnected, reason <n>` | Wi-Fi failed. `201` no such network in range; `202` or `15` wrong password; `204` the handshake never started (an iPhone hotspot whose Personal Hotspot screen is not open) |
| `screen 2 of 5, from flash` | Showed a screen it already holds. No Wi-Fi was used. This is the normal line, four times out of five. `(DOWN)` or `(UP)` after it means a press in the browsing window |
| `browsing window: open 60 s, 59 s of it in light sleep, 0 presses. This screen has 540 s left` | The minute after an action is over. The first number is how long the device was lightly awake, which is what the window costs. Then it deep sleeps for the time left |
| `deep sleep for 540 s` | Asleep until the screen's time is up. `deep sleep for 500 ms, to start again` is not a sleep: the browsing window handing over to a fresh start, for OK or a timed change |
| `OK: starting again to fetch fresh screens` | OK was pressed in the browsing window |
| `nothing to do yet` | The shop keeps one screen up and its numbers are not due. Back to sleep |
| `screens: HTTP 200, result 0, 5 screens, 600 s each, fresh for 3000 s, rotate 1` | Went online and got the five; each stays up 600 seconds, and it comes back for fresh ones after 3,000. `HTTP 304, result 1` means it already held exactly these. `1 screens` is normal for Hello, a notice, or quiet hours. `rotate 0` is a shop that keeps one screen up |
| `screen 3 of 5. Each stays 600 s, fresh for 3000 s, the timer moves on` | After a fetch: where it is, and the timings the server gave |
| `held screen 3 is damaged` | A stored picture failed its check. It asks the server instead |
| `screen: HTTP 200, result 0, refresh 600 s` | Firmware before 0.5.0 only: got one new picture; will sleep 600 seconds. `HTTP 304, result 1` means the same picture as before, nothing redrawn. `result 2` means the token was refused. `result 3` means the request failed |
| `not registered: no device token` | Shows "Not registered" |
| `server rejected this device's token` | Shows "Needs our help", tries again in 6 hours |
| `failure <n>: <what>` | A failed wake-up. It retries after 1, 2, then 5 minutes, for the same screen. The problem screen appears at the third in a row. DOWN and UP still show the screens it holds |
| `awake too long, going back to sleep` | A wake-up passed 90 seconds. Something hung |

A very long `refresh` number, such as `refresh 29640 s`, is quiet hours: the
server is telling the device to sleep until the shop's morning.

### Without a cable

- **The LED** blinks twice when Wi-Fi connects, then stays lit until the
  device sleeps. No blink means it never got online.
- **OK** refreshes now, which is how you make a device pick up a change on
  the server. **DOWN** (the bottom side button) shows the next screen, and
  from the fifth goes back to the first. Both wake a sleeping device.
  Neither DOWN nor UP goes online: the LED stays off.
- **UP** (the top side button) shows the previous screen, but only within a
  minute of the screen changing or a button being pressed. It cannot wake a
  sleeping device.
- **Hold OK 5 seconds** for Wi-Fi setup. **Hold DOWN 3 seconds** to switch
  off. **Hold UP 3 seconds while turning on** for Wi-Fi setup.
- **The device ID** is on the "Not registered" and "Needs our help" screens,
  and at the foot of the Wi-Fi setup page.

### Firmware tools

| Tool | Use |
|---|---|
| `tools/provision.py … --no-ship` | Register and flash, but leave the device on instead of switching it off for boxing |
| `tools/provision.py … --wifi-ssid <name> --wifi-password <pw>` | Pre-load Wi-Fi, so there is no setup page to go through |
| `tools/check_release.py <image>` | Says whether an image is a clean release build |
| `tools/dev_server.py --images <folder>` | A stand-in server that serves PNGs from a folder and accepts any token. For looking at a picture on the panel |
| `tools/flash.sh` | Flashes the newest full image with no token. The device then shows "Not registered" |

## The server

### Settings that help when debugging

All settings come from the environment. `src/config.rs` has the full list.

| Variable | Use |
|---|---|
| `RUST_LOG=info,tower_http=debug` | Logs every request, with its address. Noisy: for a short look, not for leaving on |
| `PULSEBOARD_REFRESH_SECONDS=60` | Devices check in every minute instead of every ten. Anything lower is treated as 60 |
| `PULSEBOARD_BIND=0.0.0.0:8080` | Lets a device on your Wi-Fi reach a server on your Mac. The default only listens to the Mac itself |
| `PULSEBOARD_DB=<file>` | Use a scratch database and leave the real one alone |
| `PULSEBOARD_ADMIN_TOKEN=<anything>` | Turns on `/admin` locally. Open `http://127.0.0.1:8080/admin` and type the same value to sign in |

### Commands for looking

With `cargo`, put the command after `--`. On Fly, run it with
`fly ssh console -a pulseboard-server -C "pulseboardserver <command>"`.

| Command | Shows |
|---|---|
| `status` | Every device: last check-in, battery, current screen, firmware, and whether the data is example data |
| `device list` | Every device, `registered` or `revoked`, and its shop. A unit is listed once |
| `shop list` | Every shop with its time zone, currency and device count |
| `settings-link <shop>` | A link to the shop's settings page, where quiet hours are turned off |
| `render-previews --shop <shop> --out <folder>` | The shop's screens as PNGs, exactly as its device would get them |
| `render-previews` | The example store's screens, with no database needed |

### Addresses

| Address | Use |
|---|---|
| `/` | Sends a visitor to `/about` |
| `/about` | What a Pulseboard is, for anyone. No sign-in. Its pictures are example screens, such as `/about/screens/sales_today.png` |
| `/healthz` | Answers `ok`. Is the server up? On Fly it also wakes a sleeping machine |
| `/admin` | One row per device. Sign in with the admin token; it lasts a week. Updates itself every 30 seconds |
| `POST /connectiontest` | Only writes "connection test received" to the log. For the firmware's connection-test option |

### The device's check-in history

Every check-in is kept, with the time, why the device woke, the screen it
got, its battery and its Wi-Fi signal. There is no command for it yet. On
your Mac:

```bash
sqlite3 pulseboard.db "SELECT at, wake_reason, screen, battery_percent, wifi_rssi
                       FROM device_telemetry ORDER BY at DESC LIMIT 20;"
```

On Fly, take a copy first, and delete both copies afterwards:

```bash
curl https://pulseboard-server.fly.dev/healthz
fly ssh console -a pulseboard-server -C "pulseboardserver backup /data/copy.db"
fly ssh sftp get /data/copy.db copy.db -a pulseboard-server
fly ssh console -a pulseboard-server -C "rm /data/copy.db"
sqlite3 copy.db "SELECT at, wake_reason, screen FROM device_telemetry ORDER BY at DESC LIMIT 20;"
rm copy.db
```

Times are UTC. A check-in is the device going online, which it does for
fresh numbers: a healthy device shows a `timer` row about every fifty
minutes, not every ten. (Before 0.5.0 it was every ten.) Only `boot` and
`button_…` rows means it has never woken by itself. Since 0.6.0 DOWN leaves
no row: it does not go online. `screen` is the one the device was on.

### Pretending to be a device

On a local server, register a made-up device and ask for its screens:

```bash
cargo run -- device register AA:BB:CC:DD:EE:01 <shop domain>      # prints a token
curl -i -o screens.bin http://127.0.0.1:8080/devices/screens \
    -H "Authorization: Bearer <the token>" \
    -H "X-Device-Mac: AA:BB:CC:DD:EE:01" -H "X-Firmware-Version: 0.6.0" \
    -H "X-Wake-Reason: timer" -H "X-Max-Screens: 8" -H "X-Screen-Index: 2"
```

`200` with 75,000 bytes is five screens: always the first five of the shop's
list, whatever `X-Screen-Index` says. That header is the device's place in
them, and the server only writes it down for `/admin`. In the reply,
`X-Refresh-Seconds` is how long each screen stays up, `X-Batch-Seconds` how
long before the device comes back, and `X-Rotate` whether its timer moves
on. Send the reply's `ETag` back as `If-None-Match` and the answer is `304`:
the device already holds these.

`200` with 15,000 bytes is one screen: a notice, or quiet hours. `401` means
the token is not known. `X-Wake-Reason: boot` on the first request gets the
Hello screen.

`/devices/screen` (no `s`) is the old request for one screen, which firmware
before 0.5.0 uses. There `X-Wake-Reason: button_next` steps to the next
screen.

### Numbers worth knowing

| What | Value |
|---|---|
| Each screen stays up | 600 seconds |
| Screens a device holds | 5: the first five of the shop's list |
| The device goes online | about every 50 minutes (3,000 seconds), for fresh numbers |
| The display moves to the next screen | every 600 seconds by itself, unless the shop switched that off |
| The browsing window, when UP works | 60 seconds after any action |
| Quiet hours on a new shop | on, 22:00 to 07:00, shop time |
| "Hello, \<store\>" stays for | 60 seconds |
| "Data delayed" replaces the screens after | 3 hours without fresh numbers |
| `/admin` flags a device as silent after | 2 hours |
| `/admin` flags a low battery under | 20% |
| The warehouse is checked every | 5 minutes |

## Fly

| Command | Shows |
|---|---|
| `fly logs -a pulseboard-server` | The server's log, live. Add `--no-tail` for what is there now |
| `fly status -a pulseboard-server` | The machine and whether it is started |
| `fly machine status <machine id> -a pulseboard-server` | Its recent starts and stops, and what asked for them |
| `fly releases -a pulseboard-server` | Every deploy |
| `fly volumes list -a pulseboard-server` | The database's volume, and the machine it is attached to |
| `fly secrets list -a pulseboard-server` | Which secrets are set. Names only, never the values |

"Trial machine stopping" in the log is Fly's free trial stopping the machine
after 5 minutes. A request wakes it again and the database is kept.

DEPLOY.md has how the server is set up and how to deploy.

## Tests and pictures

```bash
cargo test                                         # everything
cargo test --test e2e                              # a fake device against a live server
PULSEBOARD_UPDATE_GOLDEN=1 cargo test --test golden    # accept a screen you changed on purpose
cargo run -- render-previews && open previews/contact_sheet.png
```
