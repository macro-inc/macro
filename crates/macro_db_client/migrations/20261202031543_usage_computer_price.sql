-- What a teammate's computer costs: one rate, $0.21 per awake hour, billed
-- per minute (3500 micro-dollars) on the teammate bill. Our own cost is not
-- metered per computer yet, so it is recorded at the rate. See
-- crates/hosted_runtimes (AwakeMeter) and crates/usage_ledger.
SET LOCAL lock_timeout = '3s';

INSERT INTO usage_price (id, sku, team_id, effective_from, cost_micros_per_unit, price_micros_per_unit)
VALUES ('0193a1b2-0000-7000-8000-0000000000d1', 'computer.time.standard', NULL, '2026-12-01T00:00:00Z', 3500, 3500)
ON CONFLICT (id) DO NOTHING;
