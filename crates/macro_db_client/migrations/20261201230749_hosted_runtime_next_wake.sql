ALTER TABLE hosted_runtime
    -- When the computer's agent teammate next has something scheduled (a
    -- reminder, a 9:00 wake), as its guest last reported it; null when
    -- nothing is. Relief doesn't hibernate a computer due soon, and wakes a
    -- hibernated one just before.
    ADD COLUMN next_wake_at TIMESTAMPTZ;

CREATE INDEX hosted_runtime_next_wake_at_idx
    ON hosted_runtime (host_id, next_wake_at)
    WHERE next_wake_at IS NOT NULL;
