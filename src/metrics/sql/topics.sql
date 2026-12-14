-- Screen 10, Topics: the five tags on the most tickets in a range of days.
-- A ticket with two tags counts once under each.
--   ?1  start of the range
--   ?2  end of the range
SELECT tt.tag_name, COUNT(DISTINCT tt.ticket_id) AS tickets
FROM gorgias_bridge_ticket_tags tt
JOIN gorgias_fact_tickets t
  ON t.source_connection_id = tt.source_connection_id AND t.ticket_id = tt.ticket_id
WHERE NOT t.spam AND t.trashed_at IS NULL
  AND t.created_at >= ?1 AND t.created_at < ?2
GROUP BY tt.tag_name
ORDER BY tickets DESC, tt.tag_name
LIMIT 5
