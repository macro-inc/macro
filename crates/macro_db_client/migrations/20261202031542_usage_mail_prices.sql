-- What an agent teammate's mailbox calls cost: deadsimple.email's per-call
-- prices, charged on the teammate bill at the same price (no margin yet),
-- one unit per call. See crates/agent_mailbox (MailCall) and
-- crates/usage_ledger.
SET LOCAL lock_timeout = '3s';

INSERT INTO usage_price (id, sku, team_id, effective_from, cost_micros_per_unit, price_micros_per_unit)
VALUES
    ('0193a1b2-0000-7000-8000-0000000000c1', 'mail.inbox.created', NULL, '2026-12-01T00:00:00Z', 1000000, 1000000),
    ('0193a1b2-0000-7000-8000-0000000000c2', 'mail.message.sent', NULL, '2026-12-01T00:00:00Z', 10000, 10000),
    ('0193a1b2-0000-7000-8000-0000000000c3', 'mail.message.read', NULL, '2026-12-01T00:00:00Z', 5000, 5000)
ON CONFLICT (id) DO NOTHING;
