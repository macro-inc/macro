-- Connect's price is $1.70 per active user a month. Customers still on the old
-- $2 default move with it; a price set on purpose stays.
ALTER TABLE customers ALTER COLUMN price_per_user_cents SET DEFAULT 170;
UPDATE customers SET price_per_user_cents = 170 WHERE price_per_user_cents = 200;
