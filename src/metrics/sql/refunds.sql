-- Screen 5, Refunds: every refund made in a range of days.
--   ?1  start of the range
--   ?2  end of the range
-- The amount sums the refunded line items, so it leaves out refunded shipping.
SELECT order_id, created_at, amount, is_full_refund
FROM shopify_fact_refunds
WHERE created_at >= ?1 AND created_at < ?2
ORDER BY created_at
