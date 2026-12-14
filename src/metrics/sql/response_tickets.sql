-- Screen 4, Response: when each recent ticket arrived and how long its first
-- reply took. The reply's own time is arrival plus that many seconds, which
-- is added up outside SQL.
--   ?1  start of the range (a week before yesterday, to catch slow replies)
--   ?2  now
SELECT created_at, first_response_time_seconds
FROM gorgias_fact_tickets
WHERE NOT spam AND trashed_at IS NULL
  AND created_at >= ?1 AND created_at < ?2
ORDER BY created_at
