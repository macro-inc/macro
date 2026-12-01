-- Which brain migrations each agent teammate was asked to run and what it
-- answered. A migration's state lives in the agent's repository, as the
-- frontmatter of .migrations/<NN>/MIGRATION.md on main; agent_git rewrites a
-- repo's rows from those manifests after every accepted push (and when it
-- asks), so nothing else writes here and a lost row heals on the next push.
-- manifest_blob is the manifest's git blob, so a push only re-reads the
-- manifests that changed. The repo's rows go with its repo.
-- The foreign key to agent_repos briefly locks it against writes; don't queue
-- behind a long transaction.
SET LOCAL lock_timeout = '5s';

CREATE TABLE teammate_repo_migration (
    agent_user_id TEXT NOT NULL REFERENCES agent_repos (agent_user_id) ON DELETE CASCADE,
    migration_id INTEGER NOT NULL CHECK (migration_id > 0),
    status TEXT NOT NULL CHECK (status IN ('requested', 'applied', 'adapted', 'declined', 'failed')),
    requested_at TIMESTAMPTZ NOT NULL,
    decided_at TIMESTAMPTZ,
    decided_by TEXT,
    reason TEXT,
    commit_sha TEXT,
    manifest_blob TEXT NOT NULL,
    indexed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (agent_user_id, migration_id)
);

-- Rollout and reminders: the brains asked for one migration, by status.
CREATE INDEX teammate_repo_migration_by_migration
    ON teammate_repo_migration (migration_id, status, requested_at);
