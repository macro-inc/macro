-- When a computer's current image arrived. A guest refusal of a runtime
-- update recorded before then says nothing about the new image's runtime, so
-- the release rollout does not count it toward skipping the computer. NULL
-- for computers whose image has not changed since this column existed. A
-- nullable column without a default changes only the catalog: no rewrite,
-- and the ACCESS EXCLUSIVE lock is brief; wait for it no longer than this.
SET LOCAL lock_timeout = '3s';

ALTER TABLE hosted_runtime ADD COLUMN image_changed_at TIMESTAMPTZ;
