-- A shop no longer has a domain. It was the shop's Shopify address, from
-- when the server talked to Shopify. Nothing has used it for that since, and
-- it had become only the word a command named the shop by. A command now
-- names a shop by its name.
--
-- So two shops may not share a name. Where they do, the older keeps it and
-- the newer gets its number added: "Example Store (3)". Rename it afterwards
-- with `shop edit`.
UPDATE shops
SET name = name || ' (' || id || ')'
WHERE EXISTS (
    SELECT 1 FROM shops older
    WHERE older.id < shops.id AND older.name = shops.name COLLATE NOCASE
);

-- SQLite cannot drop a column that is UNIQUE, so the table is made again
-- without it. This runs with foreign keys off (see REBUILDS in
-- src/db/mod.rs): with them on, dropping the old table would delete every
-- shop's settings, numbers and links, and unlink its devices.
CREATE TABLE shops_new (
    id               INTEGER PRIMARY KEY,
    name             TEXT NOT NULL,             -- shown on the device's footer; how a command names the shop
    timezone         TEXT NOT NULL,             -- IANA name, set by us
    currency         TEXT NOT NULL,             -- ISO 4217
    -- For the future Upcroft connection. Nothing reads this yet.
    upcroft_store_id TEXT,
    -- Send new firmware to every device of this shop.
    ota_rollout      INTEGER NOT NULL DEFAULT 0,
    created_at       TEXT NOT NULL
);
INSERT INTO shops_new (id, name, timezone, currency, upcroft_store_id, ota_rollout, created_at)
SELECT id, name, timezone, currency, upcroft_store_id, ota_rollout, created_at FROM shops;
DROP TABLE shops;
ALTER TABLE shops_new RENAME TO shops;

-- "tidebreak outfitters" and "Tidebreak Outfitters" are the same shop.
CREATE UNIQUE INDEX shops_name ON shops (name COLLATE NOCASE);
