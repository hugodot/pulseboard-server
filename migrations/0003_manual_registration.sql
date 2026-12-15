-- Devices no longer register themselves. We register each one with a shop
-- (`device register`), so there are no pairing codes and no split between
-- development and factory units.

-- A unit that registered itself and was never linked to a shop has nothing
-- to show. Its token stops working.
UPDATE devices SET state = 'revoked' WHERE state = 'unpaired' OR shop_id IS NULL;

ALTER TABLE devices DROP COLUMN pair_code;
ALTER TABLE devices DROP COLUMN factory;

-- The state 'paired' now simply means: registered with a shop.
