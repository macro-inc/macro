-- no-transaction
-- Channel name search finds the people whose profile name a word matches
-- before it reads any channel's members (pg_trgm is created by
-- 20260106165341). match_channel_names.sql spells the expression identically,
-- or the planner cannot use this index. fastupdate is off: profiles change
-- rarely, so a pending list would fill over weeks and every search would read
-- it.
-- Keep one statement: CONCURRENTLY cannot run in a multi-statement implicit transaction.
-- An interrupted build can leave an INVALID index; drop it before running this again.
-- Rollback: DROP INDEX CONCURRENTLY IF EXISTS idx_macro_user_info_name_trgm;
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_macro_user_info_name_trgm
    ON macro_user_info USING gin (
        (COALESCE(first_name, '') || ' ' || COALESCE(last_name, '')) gin_trgm_ops
    )
    WITH (fastupdate = off);
