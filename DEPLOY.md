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
| `PULSEBOARD_ADMIN_TOKEN` | Yes | Password for `/admin`. Make one with `openssl rand -hex 24`. **Secret.** |
| `PULSEBOARD_BIND` | | Default `127.0.0.1:8080`. The Docker image uses `0.0.0.0:8080`. |
| `PULSEBOARD_DB` | | Default `pulseboard.db`. The Docker image uses `/data/pulseboard.db`. |
| `PULSEBOARD_FIRMWARE_DIR` | | Default `firmware`. The Docker image uses `/data/firmware`. |
| `PULSEBOARD_REFRESH_SECONDS` | | Default `600`: how long a device sleeps between updates. |
| `SHOPIFY_API_KEY`, `SHOPIFY_API_SECRET` | For conversion | The Shopify app that shops connect through. **Secret.** |

Leave the Shopify pair unset and its Connect button shows "not available
yet". Everything else keeps working.

## Fly.io

Fly is connected to the GitHub repo. It made the app `pulseboard-server` in
region `iad` on 14 Dec 2026 and deploys the `main` branch. Expect a push to
`main` to start a deploy.

### What is there now: a trial setup

`fly.toml` as committed uses the settings Fly generated: **no volume, and the
machine stops when idle.** It costs almost nothing.

The database is inside the machine, so every stop and every deploy empties
it: shops, devices and settings links are gone. That is fine for checking
that the server builds and answers:

```bash
curl https://pulseboard-server.fly.dev/healthz   # -> ok
```

It is not fine for a device. A unit would lose its link the first time the
machine went to sleep. No secrets are set either, so there is no `/admin`
and no account can be connected.

### Before a device depends on it

```bash
brew install flyctl
fly auth login
cd source/pulseboardserver
```

1. Create the volume (1 GB is plenty). This is the step that costs money,
   with the next one: a few dollars a month together.

   ```bash
   fly volumes create pulseboard_data --size 1 --region iad -a pulseboard-server
   ```

2. In `fly.toml`, mount it and keep the machine up. The server refreshes
   numbers in the background, so it must not sleep.

   ```toml
   [mounts]
     source = "pulseboard_data"
     destination = "/data"

   [http_service]
     auto_stop_machines = "off"
     min_machines_running = 1
   ```

   One volume, one machine: SQLite is a single file and must not be shared.

3. Set the secrets. They go straight into Fly's secret store:

   ```bash
   fly secrets set \
     PULSEBOARD_MASTER_KEY="$(openssl rand -hex 32)" \
     PULSEBOARD_ADMIN_TOKEN="$(openssl rand -hex 24)"
   ```

   Write both down in the password manager at the same time: Fly will not
   show them again. Add the Shopify app's key and secret the same way when
   you have them.

4. Deploy (push to `main`, or `fly deploy`). To use your own domain, set
   `PULSEBOARD_PUBLIC_URL` in `fly.toml` to it, then:

   ```bash
   fly certs add api.pulseboard.example
   fly certs show api.pulseboard.example     # shows the DNS records to add
   curl https://api.pulseboard.example/healthz   # -> ok
   ```

5. Admin commands run inside the machine:

   ```bash
   fly ssh console -C "pulseboardserver shop list"
   fly ssh console -C "pulseboardserver status"
   ```

   Devices are registered from the bench: `tools/provision.py` in the
   firmware project talks to this server with the admin token
   (ONBOARDING.md). To register one by hand instead and get its token:

   ```bash
   fly ssh console -C "pulseboardserver device register AA:BB:CC:DD:EE:FF tidebreak-outfitters.myshopify.com"
   ```

### Backups on Fly

This needs the volume from the steps above. Until then there is nothing to
back up.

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

Then open `https://api.pulseboard.example/admin?token=<admin token>`.
ONBOARDING.md has the full checklist for a new shop.
