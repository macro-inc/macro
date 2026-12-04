-- The retired freeze of an agent's computer during a take-over left these:
-- nothing has read or written them since a take-over stopped freezing the
-- agent. The partial index goes with its columns. The table holds one row
-- per take-over, so the drop is brief; the lock timeout keeps it from
-- queueing writes behind a long wait.
SET LOCAL lock_timeout = '5s';

ALTER TABLE computer_screen_drives
    DROP COLUMN thaw_settled_at,
    DROP COLUMN thaw_settled,
    DROP COLUMN thaw_tried_at,
    DROP COLUMN thaw_failures,
    DROP COLUMN thaw_first_failed_at;
