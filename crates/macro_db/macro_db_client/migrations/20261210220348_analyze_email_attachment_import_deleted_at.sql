-- A column added without statistics makes the planner guess that `IS NULL`
-- keeps 0.5% of rows, so every attachment query that now filters on
-- import_deleted_at IS NULL would plan for 200 times fewer rows than it reads
-- until email_attachments is next analyzed. Sampling the one column restores
-- the estimate (all rows null). Its own migration, because ANALYZE takes only
-- SHARE UPDATE EXCLUSIVE, which blocks no reads or writes, and in either
-- earlier migration it would lengthen a lock that does.

SET LOCAL lock_timeout = '5s';

ANALYZE email_attachments (import_deleted_at);
