# Debugging Pulseboard

One page for both halves: every debug setting, where to look, and what the
usual symptoms mean. The device firmware is in `../pulseboardfirmware`; the
server is this folder.

## Start here: what you see, and what it usually is

| You see | Usual cause | Check |
|---|---|---|
| The device stopped checking in | **Quiet hours.** A new shop has them on, 22:00 to 07:00 in the shop's own time zone. The server tells the device to sleep until morning | The shop's time zone (`shop list`) against the clock. Fix the zone or turn quiet hours off, then press OK on the device |
| "Last check-in" is 40 minutes old | Normal on firmware 0.5.0. The device goes online once per batch of five screens, about every 50 minutes, and shows the screens in between from its own flash | The "Screen" column on `/admin` says `late_orders +4` for a batch of five |
| It checks in only now and then | **A phone hotspot.** A hotspot stops broadcasting when nothing is using it, so a device that slept for ten minutes cannot find it again | Which Wi-Fi the device is on. On a hotspot this is expected: it only checks in while the hotspot is awake |
| The screen stays the same all day | Screens that move on by themselves are switched off for the shop, or the device is not checking in | The switch under "Screens" on the shop's settings page; "Last check-in" on `/admin` |
| It checks in but the picture does not change | With rotation off, the same picture means "nothing new": the panel is left alone on purpose. The example data never changes | Not a fault. Press DOWN, or switch rotation on |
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
| Seconds the setup page stays open | 600 | |
| Low-battery voltage | 3350 mV | Below this it shows "Please charge me" |

### Reading the device's log

```bash
cd ../pulseboardfirmware
. ~/esp/esp-idf/export.sh
idf.py -p /dev/cu.usbmodemXXXX monitor      # Ctrl+] to quit
```

A normal build drops off USB when it sleeps. Use a stay-awake build to watch
more than one wake-up.

| Line | Meaning |
|---|---|
| `wake: <why>, device AA:BB:…` | Why it woke, and the device's ID. `timer`, `boot`, `button_refresh` (OK) or `button_next` (DOWN) |
| `battery 3984 mV (78%)` | Add `, charging` when on USB |
| `connecting to "<name>"` then `got IP …` | Wi-Fi worked |
| `disconnected, reason <n>` | Wi-Fi failed. `201` no such network in range; `202` or `15` wrong password; `204` the handshake never started (an iPhone hotspot whose Personal Hotspot screen is not open) |
| `screen 2 of 5, from flash. Next in 600 s` | Showed the next screen it already holds. No Wi-Fi was used. This is the normal line, four times out of five |
| `screens: HTTP 200, result 0, 5 screens, 600 s each` | Went online and got a new batch of five; each stays up 600 seconds. `1 screens` is normal for Hello, quiet hours, or a shop that keeps one screen up |
| `held screen 3 is damaged` | A stored picture failed its check. It asks the server instead |
| `screen: HTTP 200, result 0, refresh 600 s` | Firmware before 0.5.0 only: got one new picture; will sleep 600 seconds. `HTTP 304, result 1` means the same picture as before, nothing redrawn. `result 2` means the token was refused. `result 3` means the request failed |
| `not registered: no device token` | Shows "Not registered" |
| `server rejected this device's token` | Shows "Needs our help", tries again in 6 hours |
| `failure <n>: <what>` | A failed wake-up. It retries after 1, 2, then 5 minutes. The problem screen appears at the third in a row |
| `awake too long, going back to sleep` | A wake-up passed 90 seconds. Something hung |

A very long `refresh` number, such as `refresh 29640 s`, is quiet hours: the
server is telling the device to sleep until the shop's morning.

### Without a cable

- **The LED** blinks twice when Wi-Fi connects, then stays lit until the
  device sleeps. No blink means it never got online.
- **OK** refreshes now. **DOWN** shows the next screen. Both wake a sleeping
  device, which is how you make it pick up a change on the server.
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

All settings come from the environment. README.md has the full list.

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

Times are UTC. A check-in is the device going online, which firmware 0.5.0
does once per batch: a healthy device shows a `timer` row about every fifty
minutes, not every ten. (Before 0.5.0 it was every ten.) Only `boot` and
`button_…` rows means it has never woken by itself.

### Pretending to be a device

On a local server, register a made-up device and ask for its screens:

```bash
cargo run -- device register AA:BB:CC:DD:EE:01 <shop domain>      # prints a token
curl -i -o screens.bin http://127.0.0.1:8080/devices/screens \
    -H "Authorization: Bearer <the token>" \
    -H "X-Device-Mac: AA:BB:CC:DD:EE:01" -H "X-Firmware-Version: 0.5.0" \
    -H "X-Wake-Reason: timer" -H "X-Max-Screens: 8" -H "X-Screens-Shown: 5"
```

`200` with 75,000 bytes is five screens. `X-Screens-Shown` is how many of the
last batch are done with, so `5` asks for the next five. `/devices/screen`
(no `s`) is the old request for one screen, which firmware before 0.5.0 uses.

`200` with 15,000 bytes is a screen. `X-Refresh-Seconds` in the reply is how
long the device would sleep. `401` means the token is not known. Use
`X-Wake-Reason: button_next` to step to the next screen, and `boot` on the
first request to get the Hello screen.

### Numbers worth knowing

| What | Value |
|---|---|
| Each screen stays up | 600 seconds |
| Screens fetched at once | 5 |
| The device goes online | once per batch: about every 50 minutes |
| The display moves to the next screen | every 600 seconds by itself, unless the shop switched that off |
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
