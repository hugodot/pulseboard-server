-- Screens 3 and 4: open tickets where the customer wrote last and is waiting
-- for a reply, longest wait first. One row per tag, as above.
--   ?1  now
-- Spam, trashed and snoozed tickets are left out. Internal notes and deleted
-- messages do not count as a reply.
WITH last_agent AS (
  SELECT source_connection_id, ticket_id, MAX(sent_at) AS last_agent_at
  FROM gorgias_fact_messages
  WHERE from_agent AND is_public AND deleted_at IS NULL
  GROUP BY source_connection_id, ticket_id)
SELECT t.ticket_id, t.subject, t.last_received_message_at, tt.tag_name
FROM gorgias_fact_tickets t
LEFT JOIN last_agent a
       ON a.source_connection_id = t.source_connection_id AND a.ticket_id = t.ticket_id
LEFT JOIN gorgias_bridge_ticket_tags tt
       ON tt.source_connection_id = t.source_connection_id AND tt.ticket_id = t.ticket_id
WHERE t.status = 'open' AND NOT t.spam AND t.trashed_at IS NULL
  AND (t.snooze_at IS NULL OR t.snooze_at <= ?1)
  AND (a.last_agent_at IS NULL OR a.last_agent_at < t.last_received_message_at)
ORDER BY t.last_received_message_at, t.ticket_id
