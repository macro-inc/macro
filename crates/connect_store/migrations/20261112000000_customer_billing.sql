-- Customers outside Macro: an account that can be suspended and priced, keys
-- a customer names and rotates itself, and the usage an invoice is made from.
-- Existing customers keep working: active, at the default price.
ALTER TABLE customers
    ADD COLUMN status text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'suspended')),
    ADD COLUMN billing_email text,
    ADD COLUMN price_per_user_cents integer NOT NULL DEFAULT 200 CHECK (price_per_user_cents >= 0),
    ADD COLUMN stripe_customer_id text;

ALTER TABLE customer_api_keys
    ADD COLUMN name text,
    ADD COLUMN last_used_at timestamptz;

-- Successful requests per key, UTC day, and kind.
CREATE TABLE usage_daily (
    customer_id uuid NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
    api_key_id uuid NOT NULL REFERENCES customer_api_keys(id) ON DELETE CASCADE,
    day date NOT NULL,
    kind text NOT NULL,
    count bigint NOT NULL DEFAULT 0,
    PRIMARY KEY (customer_id, api_key_id, day, kind)
);

-- The billable unit: each user seen in a UTC calendar month, once. `period`
-- is the first of the month.
CREATE TABLE usage_users (
    customer_id uuid NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
    period date NOT NULL,
    external_user_id text NOT NULL,
    first_seen_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (customer_id, period, external_user_id)
);
