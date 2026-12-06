-- The demo service is gone. Dropping a customer from the seed leaves its key
-- working, so revoke it here. Its customer, users, and connections stay.
UPDATE customer_api_keys
SET revoked_at = now()
WHERE revoked_at IS NULL
    AND customer_id IN (SELECT id FROM customers WHERE name = 'Connect demo');
