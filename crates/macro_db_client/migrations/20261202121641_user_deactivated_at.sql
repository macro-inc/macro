-- When an account was deactivated: an agent teammate's account when the
-- teammate is removed (its seat goes; the account and what it shared stay).
-- NULL while the account is active, so every existing user reads active.
-- A nullable column with no default is a metadata-only change: no rewrite,
-- no backfill. The brief ACCESS EXCLUSIVE lock gives up rather than queue
-- behind long transactions on "User".
SET LOCAL lock_timeout = '3s';

ALTER TABLE "User" ADD COLUMN "deactivatedAt" TIMESTAMPTZ;
