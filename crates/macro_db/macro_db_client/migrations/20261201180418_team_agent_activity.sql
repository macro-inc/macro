-- An agent teammate's live status line (crates/team_agents, domain/activity.rs):
-- one row per agent, written by the agent through the harness only when its
-- line or kind changed. Each write sends pg_notify('team_agent_activity_changed')
-- in its own statement, so every harness replica passes it to its screen
-- sockets. The table is new and empty; the foreign key takes a brief lock
-- on team_agents, bounded here.
SET LOCAL lock_timeout = '5s';

CREATE TABLE team_agent_activity (
    -- Removing the agent's seat removes its line.
    user_id    TEXT PRIMARY KEY REFERENCES team_agents (user_id) ON DELETE CASCADE,
    line       TEXT        NOT NULL CHECK (char_length(line) BETWEEN 1 AND 80 AND line !~ '[[:cntrl:]]'),
    kind       TEXT        NOT NULL CHECK (kind IN ('working', 'idle')),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
