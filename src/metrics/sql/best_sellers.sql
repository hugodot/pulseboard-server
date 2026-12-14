-- Screen 7, Best sellers: units per product for the last seven days and the
-- seven before, top five by this week's units.
--   ?1  start of the earlier seven days
--   ?2  start of the last seven days
--   ?3  start of today
SELECT p.title,
       SUM(CASE WHEN o.processed_at >= ?2 THEN li.quantity ELSE 0 END) AS this_week,
       SUM(CASE WHEN o.processed_at <  ?2 THEN li.quantity ELSE 0 END) AS last_week
FROM shopify_fact_order_line_items li
JOIN shopify_fact_orders o
  ON o.source_connection_id = li.source_connection_id AND o.order_id = li.order_id
JOIN shopify_dim_products p
  ON p.source_connection_id = li.source_connection_id AND p.product_id = li.product_id
WHERE o.processed_at >= ?1 AND o.processed_at < ?3
  AND o.financial_status <> 'voided'
GROUP BY p.title
ORDER BY this_week DESC, p.title
LIMIT 5
