-- Screen 2, Late orders: orders shipped today, and how many orders were late
-- when today began.
--   ?1  start of today
--   ?2  start of today minus the handling time: an order from before this
--       was already late at midnight
-- An order counts as shipped when all of it has shipped.
SELECT
  COUNT(*) FILTER (WHERE fulfilled_at >= ?1) AS shipped_today,
  COUNT(*) FILTER (WHERE is_paid
                     AND financial_status NOT IN ('voided', 'refunded')
                     AND processed_at < ?2
                     AND (NOT is_fulfilled OR fulfilled_at >= ?1)) AS late_at_midnight
FROM shopify_fact_orders
