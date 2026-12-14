-- Screen 9, Satisfaction: every answered Gorgias satisfaction survey in a
-- range of days. Support ratings only; product reviews are not here.
--   ?1  start of the range
--   ?2  end of the range
SELECT score, scored_at
FROM gorgias_fact_csat_surveys
WHERE is_scored
  AND scored_at >= ?1 AND scored_at < ?2
ORDER BY scored_at
