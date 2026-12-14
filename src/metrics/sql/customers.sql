-- Screen 8, Customers: every order in a range, marked as from a returning
-- customer or a new one.
--   ?1  start of the range
--   ?2  end of the range
-- The warehouse's order history is short, so "has ordered before" cannot be
-- read from it alone. Shopify's lifetime order count fills the gap: orders
-- before this one = lifetime count minus the customer's orders from this one
-- onward. Guest checkouts have no customer and count as new.
WITH o AS (
  SELECT o.processed_at, o.total_price, o.customer_id,
         c.orders_count AS lifetime_orders,
         COUNT(*) OVER (PARTITION BY o.source_connection_id, o.customer_id
                        ORDER BY o.processed_at DESC
                        ROWS UNBOUNDED PRECEDING) AS this_and_later
  FROM shopify_fact_orders o
  LEFT JOIN shopify_dim_customers c
         ON c.source_connection_id = o.source_connection_id AND c.customer_id = o.customer_id
  WHERE o.financial_status <> 'voided')
SELECT processed_at, total_price,
       CASE WHEN customer_id IS NOT NULL AND lifetime_orders - this_and_later > 0
            THEN 1 ELSE 0 END AS is_returning
FROM o
WHERE processed_at >= ?1 AND processed_at < ?2
ORDER BY processed_at
