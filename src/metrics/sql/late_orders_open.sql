-- Screen 2, Late orders: every paid order that has not shipped, oldest first.
-- Which of them are late depends on the shop's handling time, so that is
-- worked out from these rows.
SELECT name, processed_at
FROM shopify_fact_orders
WHERE is_paid AND NOT is_fulfilled
  AND financial_status NOT IN ('voided', 'refunded')
ORDER BY processed_at
