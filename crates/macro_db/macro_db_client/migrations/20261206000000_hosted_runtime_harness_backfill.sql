-- Record each computer's live harness where nothing did: an agent computer
-- on the teammate guest daemon runs no macrod, whose connect recorded it,
-- and its guest's claim records it only from this release on. The harness is
-- the one its enrollment paired (`harnesses.computer_id`, not released),
-- which the screen and the computer list name. Rerunning changes nothing: a
-- recorded harness is kept, and a harness another computer records is left
-- out (the unique `hosted_runtime_harness_idx`). One row per computer, a few
-- hundred at most; each row's lock is held only to the end of this file.
SET LOCAL lock_timeout = '3s';
SET LOCAL statement_timeout = '30s';

UPDATE hosted_runtime computer
SET harness_id = live.id
FROM harnesses live
WHERE live.computer_id = computer.id
  AND live.deleted_at IS NULL
  AND computer.harness_id IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM hosted_runtime other WHERE other.harness_id = live.id
  );
