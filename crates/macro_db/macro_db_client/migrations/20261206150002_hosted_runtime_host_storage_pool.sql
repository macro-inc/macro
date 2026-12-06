-- How full each Macro computer host's storage pool may get before purchases
-- stop landing on it, and what the host last measured of the pool. Hosts
-- whose agents predate the measurement leave the reading null: "not
-- measured", which never refuses a purchase.

-- Purchases, starts and effect leases lock these rows; never queue behind them.
SET LOCAL lock_timeout = '3s';

ALTER TABLE hosted_runtime_host
    -- Share of the pool, in percent, above which no new computer is placed
    -- on the host; its computers keep running and starting.
    ADD COLUMN pool_ceiling_percent INTEGER NOT NULL DEFAULT 85,
    -- The pool computers' disks live on: bytes used and its size, and when
    -- the host measured them. Null until a host agent that measures them
    -- reports.
    ADD COLUMN pool_used_bytes BIGINT,
    ADD COLUMN pool_total_bytes BIGINT,
    ADD COLUMN pool_measured_at TIMESTAMPTZ,
    -- NOT VALID: existing rows hold the default and nulls, which pass.
    ADD CONSTRAINT hosted_runtime_host_pool CHECK (
        pool_ceiling_percent BETWEEN 1 AND 100
        AND pool_used_bytes >= 0
        AND pool_total_bytes >= 0
    ) NOT VALID;
