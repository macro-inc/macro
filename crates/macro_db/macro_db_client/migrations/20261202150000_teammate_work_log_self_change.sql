-- A teammate's change to its own layer (its principles or persona), a
-- request from its team to revert one, and a landing's test results, in its
-- work log.
-- See crates/teammate_work_log.
SET LOCAL lock_timeout = '3s';

ALTER TYPE teammate_work_log_kind ADD VALUE 'self_change';
ALTER TYPE teammate_work_log_kind ADD VALUE 'revert_requested';
ALTER TYPE teammate_work_log_kind ADD VALUE 'tests';
