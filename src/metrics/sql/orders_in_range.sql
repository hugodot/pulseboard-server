-- Screens 5, 6 and 11: every order in a range of days, for sales and order
-- counts per day.
--   ?1  start of the range
--   ?2  end of the range
SELECT processed_at, total_price
FROM shopify_fact_orders
WHERE financial_status <> 'voided'
  AND processed_at >= ?1 AND processed_at < ?2
ORDER BY processed_at
