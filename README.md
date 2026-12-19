# Pulseboard server

The commands to run the server on your own Mac. You need Rust (`cargo`) and
nothing else. Run them from this folder.

## Start it

```bash
cargo run
```

The first run builds it, which takes a few minutes. Then open
<http://127.0.0.1:8080>. Ctrl-C stops it.

The database is `pulseboard.db` in this folder. It is made on the first
start.

## With the admin page

```bash
PULSEBOARD_ADMIN_TOKEN=letmein cargo run
```

Open <http://127.0.0.1:8080/admin> and sign in with the same word. Without
the setting there is no admin page.

## Add a shop

In a second terminal, while the server runs:

```bash
cargo run -- shop add "Example Store" --timezone Australia/Sydney --currency AUD
cargo run -- settings-link "Example Store"
```

The second command prints a link to the shop's settings page. Every command
names a shop by its name. Capitals do not matter.

## So a device can reach it

The device and the Mac must be on the same Wi-Fi.

```bash
PULSEBOARD_BIND=0.0.0.0:8080 PULSEBOARD_ADMIN_TOKEN=letmein cargo run
```

In a second terminal:

```bash
ipconfig getifaddr en0
cargo run -- device register AA:BB:CC:DD:EE:FF "Example Store"
```

The first prints the Mac's address, for example `192.168.1.23`. The device's
server address is then `http://192.168.1.23:8080`. The second registers the
device with the shop and prints its token, once.

## Every command

```bash
cargo run -- help                  # the commands
cargo run -- device --help         # the commands for devices
cargo run -- shop add --help       # one command and its options
```
