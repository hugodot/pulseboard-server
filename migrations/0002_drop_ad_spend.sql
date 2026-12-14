-- There is no source of ad spend, so the Ad return screen is gone, and with
-- it the Meta and Google Ads connections and everything stored for them.
DROP TABLE IF EXISTS ad_spend;
DELETE FROM metric_snapshots WHERE screen = 'ad_return';
DELETE FROM credentials WHERE kind IN ('meta', 'google_ads');
DELETE FROM source_status WHERE source IN ('meta', 'google_ads');
DELETE FROM oauth_states WHERE provider IN ('meta', 'google_ads');
