-- Screen 5, Refunds: the four products refunded most, by units, among
-- orders refunded in a range of days.
--   ?1  start of the range
--   ?2  end of the range
SELECT p.title, SUM(li.refunded_quantity) AS units
FROM shopify_fact_order_line_items li
JOIN shopify_dim_products p
  ON p.source_connection_id = li.source_connection_id AND p.product_id = li.product_id
WHERE li.refunded_quantity > 0
  AND EXISTS (SELECT 1 FROM shopify_fact_refunds r
              WHERE r.source_connection_id = li.source_connection_id
                AND r.order_id = li.order_id
                AND r.created_at >= ?1 AND r.created_at < ?2)
GROUP BY p.title
ORDER BY units DESC, p.title
LIMIT 4
