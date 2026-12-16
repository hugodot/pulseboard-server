-- Every number comes from the Upcroft warehouse. The server never talks to
-- Shopify itself, so the Conversion screen is gone, and with it the stored
-- Shopify tokens and the sign-in hand-off that fetched them. Nothing else
-- was ever kept in these two tables.
DELETE FROM metric_snapshots WHERE screen = 'conversion';
DELETE FROM source_status WHERE source = 'shopify';
DROP TABLE IF EXISTS credentials;
DROP TABLE IF EXISTS oauth_states;
