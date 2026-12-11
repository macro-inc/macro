-- no-transaction
-- Pull request search matches `<expression> ILIKE '%text%'` over title, owner/repo, number and
-- author login; a trigram index serves that substring match (pg_trgm is created by
-- 20260106165341). Newlines keep a match from spanning two fields. The listing query spells the
-- expression identically, or the planner cannot use this index.
-- Keep one statement: CONCURRENTLY cannot run in a multi-statement implicit transaction.
-- An interrupted build can leave an INVALID index; drop it before running this again.
-- Rollback: DROP INDEX CONCURRENTLY IF EXISTS idx_github_pull_request_search_trgm;
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_github_pull_request_search_trgm
    ON github_pull_request USING gin (
        (COALESCE(title, '') || E'\n' || owner || '/' || repo || E'\n' || number::text || E'\n'
            || COALESCE(author_login, '')) gin_trgm_ops
    );
