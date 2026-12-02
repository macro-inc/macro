-- The minutes each computer was awake (running a process, not hibernated),
-- one row per computer per UTC hour with a bit per minute, kept for billing:
-- the per-minute usage samples are pruned after a day. Setting a minute's bit
-- is idempotent, so replicas and retries may repeat it.
SET LOCAL lock_timeout = '3s';

CREATE TABLE hosted_runtime_awake_hour (
    computer_id UUID NOT NULL REFERENCES hosted_runtime (id) ON DELETE CASCADE,
    hour TIMESTAMPTZ NOT NULL,
    minutes BIT(60) NOT NULL,
    PRIMARY KEY (computer_id, hour),
    CONSTRAINT hosted_runtime_awake_hour_on_the_hour CHECK (hour = date_trunc('hour', hour))
);
