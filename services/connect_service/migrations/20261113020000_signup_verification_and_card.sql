-- A self-serve customer proves its billing email before its key reaches the
-- gateway. Every customer made before this counts as proven: operator-made
-- ones never needed it, and earlier signups were Connect's own checks.
ALTER TABLE customers ADD COLUMN email_verified_at timestamptz;
UPDATE customers SET email_verified_at = created_at;

-- The card the customer put on file itself, as Stripe reported it. Stripe
-- keeps the card; Connect keeps only what it shows the customer.
ALTER TABLE customers
    ADD COLUMN card_brand text,
    ADD COLUMN card_last4 text,
    ADD COLUMN card_added_at timestamptz;

-- One emailed verification link. Only the token's SHA-256 is kept.
CREATE TABLE email_verifications (
    token_hash bytea PRIMARY KEY,
    customer_id uuid NOT NULL REFERENCES customers (id) ON DELETE CASCADE,
    email text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    used_at timestamptz
);
CREATE INDEX email_verifications_customer ON email_verifications (customer_id, created_at);
