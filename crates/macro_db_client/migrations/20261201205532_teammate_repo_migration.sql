-- How each agent teammate answered the brain migrations its runtime carries.
-- The answers live in the agent's repository, as the frontmatter of
-- .migrations/<NN>/MIGRATION.md on main; agent_git rewrites a repo's rows
-- from those records after every accepted push, so nothing else writes here
-- and a lost row heals on the next push. A migration with no row for a repo
-- is one its teammate hasn't answered. manifest_blob is the record's git blob,
-- so a push only re-reads the records that changed. The repo's rows go with
-- its repo.
-- The foreign key to agent_repos briefly locks it against writes; don't queue
-- behind a long transaction.
SET LOCAL lock_timeout = '5s';

CREATE TABLE teammate_repo_migration (
    agent_user_id TEXT NOT NULL REFERENCES agent_repos (agent_user_id) ON DELETE CASCADE,
    migration_id INTEGER NOT NULL CHECK (migration_id > 0),
    status TEXT NOT NULL CHECK (status IN ('applied', 'adapted', 'declined', 'failed')),
    decided_at TIMESTAMPTZ NOT NULL,
    decided_by TEXT,
    reason TEXT,
    commit_sha TEXT,
    manifest_blob TEXT NOT NULL,
    indexed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (agent_user_id, migration_id)
);

-- Who hasn't answered one migration: the anti-join from agent_repos probes it.
CREATE INDEX teammate_repo_migration_by_migration
    ON teammate_repo_migration (migration_id, status);
