-- One ledger for everything metered that is not a model call, starting with
-- a teammate's computer time and mail. Each event is priced once, when it
-- is recorded, in integer micro-dollars, from the price in effect then, and
-- is never changed afterwards. See crates/usage_ledger and the usage metering
-- spec (mac-goz5.53).
SET LOCAL lock_timeout = '3s';

CREATE EXTENSION IF NOT EXISTS btree_gist;

-- What can be metered, in which unit, and which bill pays for it.
CREATE TABLE usage_sku (
    -- 'computer.time.standard', 'mail.message.sent' (usage_ledger::Sku).
    sku TEXT PRIMARY KEY,
    -- computer, mail (usage_ledger::UsageKind).
    kind TEXT NOT NULL,
    -- minute, call.
    unit TEXT NOT NULL,
    -- teammate_bill: the teammate's bill; absorbed: cost only, never billed
    -- (usage_ledger::Pool).
    pool TEXT NOT NULL,
    -- False: never billable, whatever its price (a vendor that forbids resale).
    resellable BOOLEAN NOT NULL,
    CONSTRAINT usage_sku_name CHECK (sku ~ '^[a-z0-9_]+(\.[a-z0-9_-]+)+$'),
    CONSTRAINT usage_sku_kind CHECK (sku LIKE kind || '.%'),
    CONSTRAINT usage_sku_kind_known CHECK (kind IN ('computer', 'mail')),
    CONSTRAINT usage_sku_unit CHECK (unit IN ('minute', 'call')),
    CONSTRAINT usage_sku_pool CHECK (pool IN ('teammate_bill', 'absorbed'))
);

-- What a unit costs us and what we charge for it, from a moment on: the list
-- price (team_id NULL) or a team's own. One price per SKU and team at any
-- moment. A wrong price is fixed by a new row going forward, never by
-- changing events.
CREATE TABLE usage_price (
    id UUID PRIMARY KEY,
    sku TEXT NOT NULL REFERENCES usage_sku (sku),
    team_id UUID REFERENCES team (id) ON DELETE CASCADE,
    effective_from TIMESTAMPTZ NOT NULL,
    effective_until TIMESTAMPTZ,
    -- What the provider charges us per unit, in micro-dollars.
    cost_micros_per_unit NUMERIC NOT NULL,
    -- What we charge per unit; NULL: not billable.
    price_micros_per_unit NUMERIC,
    currency TEXT NOT NULL DEFAULT 'USD',
    CONSTRAINT usage_price_cost CHECK (cost_micros_per_unit >= 0),
    CONSTRAINT usage_price_price CHECK (price_micros_per_unit IS NULL OR price_micros_per_unit >= 0),
    CONSTRAINT usage_price_usd CHECK (currency = 'USD'),
    CONSTRAINT usage_price_ordered CHECK (effective_until IS NULL OR effective_until > effective_from),
    CONSTRAINT usage_price_once EXCLUDE USING gist (
        sku WITH =,
        (COALESCE(team_id, '00000000-0000-0000-0000-000000000000'::uuid)) WITH =,
        tstzrange(effective_from, effective_until) WITH &&
    )
);

-- Each metered use, priced once. Append-only: corrections come with their
-- own column and producer when one is needed.
CREATE TABLE usage_event (
    -- UUIDv5 of the producer's idempotency key.
    id UUID PRIMARY KEY,
    occurred_at TIMESTAMPTZ NOT NULL,
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    sku TEXT NOT NULL REFERENCES usage_sku (sku),
    quantity NUMERIC NOT NULL,
    cost_micros BIGINT NOT NULL,
    -- What it is priced at; billed only when billable (priced, and its SKU
    -- resellable).
    price_micros BIGINT NOT NULL,
    billable BOOLEAN NOT NULL,
    -- The usage_price row it was priced with.
    price_row UUID NOT NULL REFERENCES usage_price (id),
    -- No foreign keys on purpose: an event is a billing record, kept after
    -- its team, payer or agent is deleted, like an invoice line.
    team_id UUID,
    user_id TEXT NOT NULL,
    agent_user_id TEXT,
    -- What it was for: a computer, a mailbox (usage_ledger::EntityType).
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    CONSTRAINT usage_event_entity_type CHECK (entity_type IN ('computer', 'mailbox')),
    CONSTRAINT usage_event_nonnegative CHECK (quantity >= 0 AND cost_micros >= 0 AND price_micros >= 0)
);

CREATE FUNCTION usage_event_immutable() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'usage events are append-only';
END;
$$;

CREATE TRIGGER usage_event_immutable
    BEFORE UPDATE OR DELETE ON usage_event
    FOR EACH ROW EXECUTE FUNCTION usage_event_immutable();


-- Each hour's events summed, kept in the same transaction as each event: what
-- month to date, the Costs tab and the spending limits read.
-- Like usage_event, kept after its team, payer or agent is deleted.
CREATE TABLE usage_rollup_hour (
    team_id UUID,
    user_id TEXT NOT NULL,
    agent_user_id TEXT,
    sku TEXT NOT NULL REFERENCES usage_sku (sku),
    hour TIMESTAMPTZ NOT NULL,
    events BIGINT NOT NULL,
    quantity NUMERIC NOT NULL,
    cost_micros BIGINT NOT NULL,
    price_micros BIGINT NOT NULL,
    billable_price_micros BIGINT NOT NULL,
    CONSTRAINT usage_rollup_hour_on_the_hour CHECK (hour = date_trunc('hour', hour)),
    CONSTRAINT usage_rollup_hour_once UNIQUE NULLS NOT DISTINCT (team_id, user_id, agent_user_id, sku, hour)
);

-- Its readers (month to date, the Costs tab, spending limits) add the
-- indexes their reads need.

-- The SKUs of the first producers: a teammate's computer minutes and its
-- Deadsimple mail calls. Their prices come with each producer.
INSERT INTO usage_sku (sku, kind, unit, pool, resellable)
VALUES
    ('computer.time.standard', 'computer', 'minute', 'teammate_bill', true),
    ('mail.inbox.created', 'mail', 'call', 'teammate_bill', true),
    ('mail.message.sent', 'mail', 'call', 'teammate_bill', true),
    ('mail.message.read', 'mail', 'call', 'teammate_bill', true)
ON CONFLICT (sku) DO NOTHING;
