-- Pulseboard server schema. Times are UTC, as RFC 3339 text.

CREATE TABLE shops (
    id               INTEGER PRIMARY KEY,
    domain           TEXT NOT NULL UNIQUE,      -- tidebreak-outfitters.myshopify.com
    name             TEXT NOT NULL,             -- shown on the device's footer
    timezone         TEXT NOT NULL,             -- IANA name, set by us
    currency         TEXT NOT NULL,             -- ISO 4217
    -- For the future Upcroft connection. Nothing reads these yet.
    upcroft_store_id TEXT,
    -- Send new firmware to every device of this shop.
    ota_rollout      INTEGER NOT NULL DEFAULT 0,
    created_at       TEXT NOT NULL
);

-- One JSON document per shop: screen order, handling time, WISMO tags,
-- quiet hours, thresholds, ad return target. See src/settings.rs.
CREATE TABLE shop_settings (
    shop_id    INTEGER PRIMARY KEY REFERENCES shops(id) ON DELETE CASCADE,
    settings   TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE devices (
    id              INTEGER PRIMARY KEY,
    mac             TEXT NOT NULL,              -- AA:BB:CC:DD:EE:FF
    -- SHA-256 of the device token, hex. The token itself is never stored.
    token_hash      TEXT NOT NULL UNIQUE,
    shop_id         INTEGER REFERENCES shops(id) ON DELETE SET NULL,
    state           TEXT NOT NULL CHECK (state IN ('unpaired', 'paired', 'revoked')),
    pair_code       TEXT,                       -- development units only
    factory         INTEGER NOT NULL DEFAULT 0, -- provisioned before shipping
    screen_pos      INTEGER NOT NULL DEFAULT 0, -- position in the shop's screen list
    greeted         INTEGER NOT NULL DEFAULT 0, -- has shown "Hello, <store>"
    ota_rollout     INTEGER NOT NULL DEFAULT 0, -- send new firmware to this device
    -- The latest check-in, copied here so the admin page is one query.
    current_screen  TEXT,
    last_seen_at    TEXT,
    battery_mv      INTEGER,
    battery_percent INTEGER,
    charging        INTEGER,
    wifi_rssi       INTEGER,
    firmware        TEXT,
    wake_reason     TEXT,
    created_at      TEXT NOT NULL
);
CREATE INDEX devices_mac ON devices(mac);
CREATE INDEX devices_shop ON devices(shop_id);

-- Every check-in, for "is it still plugged in?" and battery curves.
CREATE TABLE device_telemetry (
    id              INTEGER PRIMARY KEY,
    device_id       INTEGER NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
    at              TEXT NOT NULL,
    battery_mv      INTEGER,
    battery_percent INTEGER,
    charging        INTEGER,
    wifi_rssi       INTEGER,
    firmware        TEXT,
    wake_reason     TEXT,
    screen          TEXT
);
CREATE INDEX device_telemetry_device_at ON device_telemetry(device_id, at);

-- Store credentials, encrypted with AES-256-GCM under the master key.
-- `detail` is not secret: account names and ids, for the settings page.
CREATE TABLE credentials (
    shop_id    INTEGER NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    kind       TEXT NOT NULL,                   -- shopify, meta, google_ads, upcroft
    nonce      BLOB NOT NULL,
    ciphertext BLOB NOT NULL,
    detail     TEXT NOT NULL DEFAULT '{}',
    updated_at TEXT NOT NULL,
    PRIMARY KEY (shop_id, kind)
);

-- The numbers behind each screen, as last worked out. Devices are served
-- from here and never wait on an upstream.
CREATE TABLE metric_snapshots (
    shop_id     INTEGER NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    screen      TEXT NOT NULL,
    data        TEXT NOT NULL,                  -- JSON, see metrics::ScreenData
    -- When the source data was built (the footer's UPDATED time).
    build_time  TEXT NOT NULL,
    computed_at TEXT NOT NULL,
    PRIMARY KEY (shop_id, screen)
);

-- How each source is doing per shop: the admin page and "Data delayed".
CREATE TABLE source_status (
    shop_id       INTEGER NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    source        TEXT NOT NULL,                -- warehouse, meta, google_ads, shopify
    build_time    TEXT,                         -- warehouse only
    last_ok_at    TEXT,
    last_error    TEXT,
    last_error_at TEXT,
    PRIMARY KEY (shop_id, source)
);

-- Daily ad spend per network, in the shop's currency and time zone.
CREATE TABLE ad_spend (
    shop_id     INTEGER NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    source      TEXT NOT NULL,                  -- meta, google_ads
    day         TEXT NOT NULL,                  -- the shop's local date, YYYY-MM-DD
    spend_cents INTEGER NOT NULL,
    PRIMARY KEY (shop_id, source, day)
);

-- Links to a shop's settings page. The link carries a random token; only
-- its hash is stored. Revoking sets revoked_at.
CREATE TABLE settings_links (
    id         INTEGER PRIMARY KEY,
    shop_id    INTEGER NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL,
    revoked_at TEXT
);

-- One row per OAuth hand-off in progress, to tie the callback to a shop.
CREATE TABLE oauth_states (
    state_hash TEXT PRIMARY KEY,
    shop_id    INTEGER NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    provider   TEXT NOT NULL,
    link_token TEXT NOT NULL,                   -- where to send the owner back to
    created_at TEXT NOT NULL
);
