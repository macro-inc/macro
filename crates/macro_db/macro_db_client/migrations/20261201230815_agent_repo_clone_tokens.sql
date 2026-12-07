-- Clone tokens for agent teammates' repos (crates/agent_git): a team admin's
-- "Clone brain" mints one, read-only, for one clone of one repo, valid for
-- ten minutes and spent by that clone's first upload-pack. Only the token's
-- SHA-256 is stored. The rows are also the audit trail: who minted a token
-- for which repo, when, and when it was used. They outlive the repo, so
-- removing an agent keeps the record of who cloned its brain; a token of a
-- deleted repo opens nothing, since its repo is gone.

SET LOCAL lock_timeout = '5s';

CREATE TABLE agent_repo_clone_tokens (
    token_hash TEXT PRIMARY KEY,
    -- Not a foreign key, like minted_by: the record outlives the repo.
    agent_user_id TEXT NOT NULL,
    -- The admin who minted it; the token works only while they are one.
    minted_by TEXT NOT NULL,
    minted_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at TIMESTAMPTZ NOT NULL,
    spent_at TIMESTAMPTZ,
    CHECK (expires_at > minted_at),
    CHECK (spent_at IS NULL OR spent_at >= minted_at)
);

CREATE INDEX agent_repo_clone_tokens_agent_idx
    ON agent_repo_clone_tokens (agent_user_id, minted_at DESC);
