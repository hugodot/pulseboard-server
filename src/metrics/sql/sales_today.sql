-- Screen 1, Sales today: every order placed today so far, and every order
-- placed on the same weekday last week.
--   ?1  start of today (the store's local midnight)
--   ?2  now
--   ?3  start of the same weekday last week
--   ?4  end of that day
-- Sales are order totals (tax and shipping included). Voided orders are left out.
SELECT processed_at, total_price
FROM shopify_fact_orders
WHERE financial_status <> 'voided'
  AND (   (processed_at >= ?1 AND processed_at < ?2)
       OR (processed_at >= ?3 AND processed_at < ?4))
ORDER BY processed_at
