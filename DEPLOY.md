# Deploying the Pulseboard server

The server is one program and one SQLite file. It needs a public `https://`
address, because the devices check the certificate. This page gives the exact
commands for Fly.io, and for your own Linux machine with Caddy.

Nothing here has been run yet. The domain is not chosen: `api.pulseboard.example`
stands in for it everywhere. Swap it for the real one.

## What must be true in production

- **`https://` only.** The device trusts the usual public certificate
  authorities. Fly and Caddy both get certificates by themselves.
- **Only we can add a device.** A device cannot register itself. We register
  each one with a shop: with `device register`, or from the bench tool, which
  needs the admin token. So the admin token is a secret that can add devices
  as well as open `/admin`. Keep it long, and out of files and chat.
- **The master key lives in a secret store**, not in a file in the repo and
  not next to the backups. Without it the stored Shopify credentials cannot
  be read. Lose it and every shop has to reconnect.
- **One machine.** SQLite is a single file. Do not run two copies of the
  server on the same database.

## Settings

All settings come from the environment.

| Variable | Needed | What it is |
|---|---|---|
| `PULSEBOARD_PUBLIC_URL` | Yes | `https://api.pulseboard.example`. Used in settings links, OAuth and firmware addresses. |
| `PULSEBOARD_MASTER_KEY` | Yes | 64 hex characters. Make one with `openssl rand -hex 32`. **Secret.** |
| `PULSEBOARD_ADMIN_TOKEN` | Yes | The password you type to sign in to `/admin`, and what the bench tool uses to register devices. Make one with `openssl rand -hex 24`. **Secret.** |
| `PULSEBOARD_BIND` | | Default `127.0.0.1:8080`. The Docker image uses `0.0.0.0:8080`. |
| `PULSEBOARD_DB` | | Default `pulseboard.db`. The Docker image uses `/data/pulseboard.db`. |
| `PULSEBOARD_FIRMWARE_DIR` | | Default `firmware`. The Docker image uses `/data/firmware`. |
| `PULSEBOARD_REFRESH_SECONDS` | | Default `600`: how long a device sleeps between updates. |
| `SHOPIFY_API_KEY`, `SHOPIFY_API_SECRET` | For conversion | The Shopify app that shops connect through. **Secret.** |

Leave the Shopify pair unset and its Connect button shows "not available
yet". Everything else keeps working.

## Fly.io

The server runs on Fly as the app `pulseboard-server`, in region `iad`, at
`https://pulseboard-server.fly.dev`. It is **one machine that stays on, with
one 1 GB volume** (`pulseboard_data`) mounted at `/data`. The database lives
on the volume, so it survives restarts and deploys. Together they cost a few
dollars a month.

**Keep it at one machine.** The database is a single file. A second machine
would get its own empty copy, and a device registered on one would be
unknown to the other. Never run `fly scale count 2`.

### Deploying a new version

```bash
cd source/pulseboardserver
fly deploy --ha=false
curl https://pulseboard-server.fly.dev/healthz   # -> ok
```

`--ha=false` stops Fly adding a second machine. The server is down for a
few seconds while the machine restarts on the new version. Devices that
check in during that time try again a minute later.

**Do not count on a push to deploy.** Fly is connected to the GitHub repo,
but a push to `main` has not reliably started a release: on 15 Dec 2026 one
push was followed by a release and the next was not. Deploy with the command
above. Still treat a push to `main` as something that might deploy.

**While the Fly account is on the free trial with no card, the machine does
not stay on.** Fly stops it 5 minutes after each start; the log says "Trial
machine stopping". Any request wakes it in about a second, and the database
is kept, so devices still get their screens. Console commands need it awake:
`curl https://pulseboard-server.fly.dev/healthz` first. Adding a card at
fly.io/trial lets it stay on.

### Secrets

They go straight into Fly's secret store, and Fly cannot show them again.
Write each one down in the password manager before setting it.

```bash
fly secrets set PULSEBOARD_ADMIN_TOKEN="$(openssl rand -hex 24)"   # set on 15 Dec 2026
fly secrets set PULSEBOARD_MASTER_KEY="$(openssl rand -hex 32)"    # not set yet
```

The master key is only needed to connect a shop's Shopify account. Add the
Shopify app's key and secret the same way when you have them. Setting a
secret restarts the machine.

### Admin commands

They run inside the machine:

```bash
fly ssh console -C "pulseboardserver shop list"
fly ssh console -C "pulseboardserver status"
```

Devices are registered from the bench: `tools/provision.py` in the firmware
project talks to this server with the admin token (ONBOARDING.md). To
register one by hand instead and get its token:

```bash
fly ssh console -C "pulseboardserver device register AA:BB:CC:DD:EE:FF tidebreak-outfitters.myshopify.com"
```

### Pausing it

`fly scale count 0` stops everything and keeps the volume, so the database
is still there afterwards. `fly deploy --ha=false` brings it back. Do not
use `fly apps destroy` or `fly volumes destroy`: those delete the database.

### Your own domain

Set `PULSEBOARD_PUBLIC_URL` in `fly.toml` to the new address, deploy, then:

```bash
fly certs add api.pulseboard.example
fly certs show api.pulseboard.example     # shows the DNS records to add
curl https://api.pulseboard.example/healthz   # -> ok
```

Devices carry the server's address from when they were set up. Keep the old
address working for any that are already out.

### Setting it up again from nothing

```bash
brew install flyctl
fly auth login
cd source/pulseboardserver
fly apps create pulseboard-server
fly volumes create pulseboard_data --size 1 --region iad -a pulseboard-server
# set the secrets, as above
fly deploy --ha=false
```

How the image handles the volume: a new volume is empty and owned by root.
`deploy/docker-entrypoint.sh` hands `/data` to the server's own user at each
start and then runs the server as that user.

### Backups on Fly

Fly takes a snapshot of the volume every day and keeps it for 5 days
(`fly volumes snapshots list <volume id>`). That covers a lost machine.

Take your own copy too, at least weekly, and before any risky change:

```bash
fly ssh console -C "pulseboardserver backup /data/backup-$(date +%F).db"
fly ssh sftp get /data/backup-$(date +%F).db
fly ssh console -C "rm /data/backup-$(date +%F).db"
```

`backup` is safe while the server is running. The file holds encrypted
credentials. Keep it away from the master key.

To restore: stop the machine, put the file back as `/data/pulseboard.db`,
remove `/data/pulseboard.db-wal` and `/data/pulseboard.db-shm` if they exist,
and start the machine.

## Your own machine, with Caddy

For a small Linux server (Debian or Ubuntu) with ports 80 and 443 open and the
domain's DNS pointing at it.

```bash
# Build on the machine, or copy the binary up from a machine of the same kind.
cargo build --release
sudo install target/release/pulseboardserver /usr/local/bin/

sudo useradd --system --home /var/lib/pulseboard --create-home pulseboard
sudo -u pulseboard mkdir -p /var/lib/pulseboard/firmware

# Secrets, readable by root only.
sudo mkdir -p /etc/pulseboard
sudo tee /etc/pulseboard/env >/dev/null <<EOF
PULSEBOARD_PUBLIC_URL=https://api.pulseboard.example
PULSEBOARD_MASTER_KEY=$(openssl rand -hex 32)
PULSEBOARD_ADMIN_TOKEN=$(openssl rand -hex 24)
EOF
sudo chmod 600 /etc/pulseboard/env

sudo cp deploy/pulseboard.service /etc/systemd/system/
sudo systemctl enable --now pulseboard

sudo apt install caddy
sudo cp deploy/Caddyfile /etc/caddy/Caddyfile     # edit the domain first
sudo systemctl reload caddy
curl https://api.pulseboard.example/healthz        # -> ok
```

Copy the two generated values from `/etc/pulseboard/env` into the password
manager.

Admin commands need the same settings as the server:

```bash
sudo -u pulseboard env $(sudo cat /etc/pulseboard/env | xargs) \
  PULSEBOARD_DB=/var/lib/pulseboard/pulseboard.db pulseboardserver status
```

Backups: install `deploy/backup.sh` as `/usr/local/bin/pulseboard-backup` and
run it daily from cron as the `pulseboard` user. It keeps the last 14 copies
in `/var/lib/pulseboard/backups`. Copy them off the machine.

## Firmware updates over the air

1. Build the release: `tools/build_release.sh` in the firmware project.
2. Copy `release/pulseboard-<version>.bin` (the app image, not `-full.bin`)
   into the server's firmware folder: `/data/firmware` on Fly,
   `/var/lib/pulseboard/firmware` on your own machine.
3. Try it on one device first:

   ```bash
   pulseboardserver device rollout AA:BB:CC:DD:EE:FF on
   ```

   At its next wake-up the device downloads the image, restarts, and reports
   the new version. Check `/admin`.
4. Then roll it out shop by shop:

   ```bash
   pulseboardserver shop edit some-shop.myshopify.com --rollout on
   ```

A device only gets the address if it reports an older version, so leaving a
rollout on does no harm. If the new firmware cannot reach the server, the
device goes back to the old one by itself.

## The Shopify app

Shopify is the only account a shop connects, and only the Conversion screen
needs it. Register this server's callback address with the app:

| Callback address | Scope |
|---|---|
| `https://api.pulseboard.example/oauth/shopify/callback` | `read_reports` |

`shopifyqlQuery` needs `read_reports` and Shopify's approval for protected
customer data (level 2). Apply in the Partner Dashboard. That review has not
been started.

## After the first deploy

```bash
pulseboardserver shop add tidebreak-outfitters.myshopify.com \
    --name "Tidebreak Outfitters" --timezone America/New_York --currency USD
pulseboardserver settings-link tidebreak-outfitters.myshopify.com
```

Then open `https://api.pulseboard.example/admin` and sign in with the admin
token. It goes in the one box on the sign-in page, never in the address. A
sign-in lasts a week; changing the token signs everyone out.
ONBOARDING.md has the full checklist for a new shop.
