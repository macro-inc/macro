-- Computer time is priced by the computer's size. A computer price may name
-- a size; one that names none is for every size the team has no price of
-- its own for. Agent time has one rate whatever the computer.
-- See crates/teammate_billing (pricing.rs).
SET LOCAL lock_timeout = '3s';

ALTER TABLE teammate_price
    ADD COLUMN computer_size computer_size,
    ADD CONSTRAINT teammate_price_size_is_computers
        CHECK (kind = 'computer' OR computer_size IS NULL);

-- One price per team (or the list price), kind and size (or none) from each
-- moment.
DROP INDEX teammate_price_once;
CREATE UNIQUE INDEX teammate_price_once
    ON teammate_price (COALESCE(team_id, '00000000-0000-0000-0000-000000000000'::uuid), kind, effective_from)
    WHERE computer_size IS NULL;
CREATE UNIQUE INDEX teammate_price_once_per_size
    ON teammate_price (COALESCE(team_id, '00000000-0000-0000-0000-000000000000'::uuid), kind, computer_size, effective_from)
    WHERE computer_size IS NOT NULL;

-- The list price of a Macro-hosted computer's awake hour from December 2026:
-- $0.21 for Standard, the rate the Create screen's Review step and the DM
-- Costs tab show (teammates design, decisions D22 and D33), and in step with
-- capacity for the bigger sizes (Large holds 2 units, XL 4; see
-- hosted_runtimes' SIZE_SPECS). Before then computer time stays included.
INSERT INTO teammate_price (id, team_id, kind, computer_size, rate_minor_per_hour, currency, effective_from)
VALUES
    ('0193a1b2-0000-7000-8000-000000000003', NULL, 'computer', 'standard', 21, 'USD', '2026-12-01T00:00:00Z'),
    ('0193a1b2-0000-7000-8000-000000000004', NULL, 'computer', 'large', 42, 'USD', '2026-12-01T00:00:00Z'),
    ('0193a1b2-0000-7000-8000-000000000005', NULL, 'computer', 'xl', 84, 'USD', '2026-12-01T00:00:00Z');
