-- no-transaction
-- Channel name search finds the people a word names before it reads any
-- channel's members: an address's local part, its domain without the last
-- label, and its whole domain (pg_trgm is created by 20260106165341).
-- match_channel_names.sql spells each expression identically, or the planner
-- cannot use this index. fastupdate is off: accounts are added rarely, so a
-- pending list would fill over weeks and every search would read it.
-- Keep one statement: CONCURRENTLY cannot run in a multi-statement implicit transaction.
-- An interrupted build can leave an INVALID index; drop it before running this again.
-- Rollback: DROP INDEX CONCURRENTLY IF EXISTS idx_user_address_parts_trgm;
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_user_address_parts_trgm
    ON "User" USING gin (
        split_part(split_part(id, '|', 2), '@', 1) gin_trgm_ops,
        left(
            split_part(id, '@', 2),
            length(split_part(id, '@', 2)) - strpos(reverse(split_part(id, '@', 2)), '.')
        ) gin_trgm_ops,
        split_part(id, '@', 2) gin_trgm_ops
    )
    WITH (fastupdate = off);
