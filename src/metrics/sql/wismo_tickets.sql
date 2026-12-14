-- Screen 3, Where is it?: every ticket in a range with its tags, one row per
-- tag (and one row for a ticket with none). Whether a ticket asks where an
-- order is depends on the shop's own tag list, so that is decided from
-- these rows.
--   ?1  start of the range
--   ?2  end of the range
SELECT t.ticket_id, t.created_at, t.subject, tt.tag_name
FROM gorgias_fact_tickets t
LEFT JOIN gorgias_bridge_ticket_tags tt
       ON tt.source_connection_id = t.source_connection_id AND tt.ticket_id = t.ticket_id
WHERE NOT t.spam AND t.trashed_at IS NULL
  AND t.created_at >= ?1 AND t.created_at < ?2
ORDER BY t.created_at, t.ticket_id
