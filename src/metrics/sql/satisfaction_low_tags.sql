-- Screen 9, Satisfaction: the tag on the most tickets rated one or two stars.
--   ?1  start of the range
--   ?2  end of the range
SELECT tt.tag_name, COUNT(DISTINCT s.ticket_id) AS low_ratings
FROM gorgias_fact_csat_surveys s
JOIN gorgias_bridge_ticket_tags tt
  ON tt.source_connection_id = s.source_connection_id AND tt.ticket_id = s.ticket_id
WHERE s.is_scored AND s.score <= 2
  AND s.scored_at >= ?1 AND s.scored_at < ?2
GROUP BY tt.tag_name
ORDER BY low_ratings DESC, tt.tag_name
LIMIT 1
