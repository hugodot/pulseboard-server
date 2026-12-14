# Deploying the Pulseboard server

The server is one program and one SQLite file. It needs a public `https://`
address, because the devices check the certificate. This page gives the exact
commands for Fly.io, and for your own Linux machine with Caddy.

Nothing here has been run yet. The domain is not chosen: `api.pulseboard.example`
stands in for it everywhere. Swap it for the real one.

## What must be true in production

- **`https://` only.** The device trusts the usual public certificate
  authorities. Fly and Caddy both get certificates by themselves.
- **`PULSEBOARD_ALLOW_REGISTRATION=0`.** Shipped units are provisioned at the
  factory. With registration on, anyone could add a device. The Dockerfile,
  `fly.toml` and the systemd unit all set it to 0.
- **The master key lives in a secret store**, not in a file in the repo and
  not next to the backups. Without it the stored Shopify, Meta and Google
  credentials cannot be read. Lose it and every shop has to reconnect.
- **One machine.** SQLite is a single file. Do not run two copies of the
  server on the same database.

## Settings

All settings come from the environment.

| Variable | Needed | What it is |
|---|---|---|
| `PULSEBOARD_PUBLIC_URL` | Yes | `https://api.pulseboard.example`. Used in settings links, OAuth and firmware addresses. |
| `PULSEBOARD_MASTER_KEY` | Yes | 64 hex characters. Make one with `openssl rand -hex 32`. **Secret.** |
| `PULSEBOARD_ADMIN_TOKEN` | Yes | Password for `/admin`. Make one with `openssl rand -hex 24`. **Secret.** |
| `PULSEBOARD_ALLOW_REGISTRATION` | Yes | `0` in production. |
| `PULSEBOARD_BIND` | | Default `127.0.0.1:8080`. The Docker image uses `0.0.0.0:8080`. |
| `PULSEBOARD_DB` | | Default `pulseboard.db`. The Docker image uses `/data/pulseboard.db`. |
| `PULSEBOARD_FIRMWARE_DIR` | | Default `firmware`. The Docker image uses `/data/firmware`. |
| `PULSEBOARD_REFRESH_SECONDS` | | Default `600`: how long a device sleeps between updates. |
| `META_APP_ID`, `META_APP_SECRET` | For Meta Ads | The Meta app that shops connect through. **Secret.** |
| `GOOGLE_ADS_CLIENT_ID`, `GOOGLE_ADS_CLIENT_SECRET` | For Google Ads | The Google OAuth client. **Secret.** |
| `SHOPIFY_API_KEY`, `SHOPIFY_API_SECRET` | For conversion | The Shopify app. **Secret.** |

Leave an OAuth pair unset and that Connect button shows "not available yet".
Everything else keeps working.

## Fly.io

```bash
brew install flyctl
fly auth login
cd source/pulseboardserver
```

1. Pick an app name and region. Edit `app`, `primary_region` and
   `PULSEBOARD_PUBLIC_URL` in `fly.toml`.

2. Create the app and its volume (1 GB is plenty):

   ```bash
   fly apps create pulseboard-example
   fly volumes create pulseboard_data --size 1 --region syd
   ```

3. Set the secrets. They go straight into Fly's secret store:

   ```bash
   fly secrets set \
     PULSEBOARD_MASTER_KEY="$(openssl rand -hex 32)" \
     PULSEBOARD_ADMIN_TOKEN="$(openssl rand -hex 24)"
   ```

   Write both down in the password manager at the same time: Fly will not
   show them again. Add the OAuth app secrets the same way when you have them.

4. Deploy, then point the domain at it:

   ```bash
   fly deploy
   fly certs add api.pulseboard.example
   fly certs show api.pulseboard.example     # shows the DNS records to add
   curl https://api.pulseboard.example/healthz   # -> ok
   ```

5. Admin commands run inside the machine:

   ```bash
   fly ssh console -C "pulseboardserver shop list"
   fly ssh console -C "pulseboardserver status"
   ```

   To import a factory file, copy it up, import it, and delete it:

   ```bash
   fly ssh sftp shell          # then: put factory_records.csv /data/factory_records.csv
   fly ssh console -C "pulseboardserver import-factory /data/factory_records.csv"
   fly ssh console -C "rm /data/factory_records.csv"
   ```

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

## The OAuth apps

Each needs this server's callback address registered with the provider:

| Provider | Callback address | Scope |
|---|---|---|
| Meta | `https://api.pulseboard.example/oauth/meta/callback` | `ads_read` |
| Google Ads | `https://api.pulseboard.example/oauth/google_ads/callback` | `https://www.googleapis.com/auth/adwords` |
| Shopify | `https://api.pulseboard.example/oauth/shopify/callback` | `read_reports` |

Things to know before starting each:

- **Meta.** `ads_read` needs App Review before shops outside the app's own
  team can connect. Until then only people with a role on the app can.
- **Google Ads.** Google retired developer tokens in September 2026. Access
  now depends on the Cloud project's access level: enable the Google Ads API
  in the project that owns the OAuth client, then apply for Explorer or Basic
  access on the API's overview page in Cloud Console. Test access, which you
  get at once, only reaches test accounts.
- **Shopify.** `shopifyqlQuery` needs `read_reports` and Shopify's approval
  for protected customer data (level 2). Apply in the Partner Dashboard.

None of these reviews has been started.

## After the first deploy

```bash
pulseboardserver shop add tidebreak-outfitters.myshopify.com \
    --name "Tidebreak Outfitters" --timezone America/New_York --currency USD
pulseboardserver settings-link tidebreak-outfitters.myshopify.com
```

Then open `https://api.pulseboard.example/admin?token=<admin token>`.
ONBOARDING.md has the full checklist for a new shop.
