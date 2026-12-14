-- Screen 10, Topics: all tickets in the last seven days and the seven before.
--   ?1  start of the earlier seven days
--   ?2  start of the last seven days
--   ?3  start of today
SELECT SUM(CASE WHEN created_at >= ?2 THEN 1 ELSE 0 END) AS this_week,
       SUM(CASE WHEN created_at <  ?2 THEN 1 ELSE 0 END) AS last_week
FROM gorgias_fact_tickets
WHERE NOT spam AND trashed_at IS NULL
  AND created_at >= ?1 AND created_at < ?3
