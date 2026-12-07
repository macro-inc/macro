-- When each connection's current credential was obtained (Unix seconds),
-- so the refresh sweep can tell a token's lifetime and refresh a
-- short-lived one at half its life instead of every round. NULL for rows
-- written before (and migrated grants): the sweep's horizon alone decides.
-- A nullable column with no default: a metadata-only change, no rewrite.
ALTER TABLE connections
    ADD COLUMN issued_at bigint;
