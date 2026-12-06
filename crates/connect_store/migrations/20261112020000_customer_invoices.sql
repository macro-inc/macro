-- The Stripe invoice made for a customer's month. One per customer and month:
-- billing a month twice finds this row and makes nothing new.
CREATE TABLE customer_invoices (
    customer_id uuid NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
    period date NOT NULL,
    stripe_invoice_id text NOT NULL,
    active_users bigint NOT NULL,
    amount_cents bigint NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (customer_id, period)
);
