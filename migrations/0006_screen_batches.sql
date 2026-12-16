-- A device now fetches several screens at once and steps through them by
-- itself. screen_pos is the place in the shop's list of the first screen of
-- the batch it was last sent; batch_count is how many screens that was.
ALTER TABLE devices ADD COLUMN batch_count INTEGER NOT NULL DEFAULT 1;
