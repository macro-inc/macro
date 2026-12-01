-- The local stdio MCP servers each agent teammate's image can run (the
-- image's catalog, which the teammate reports, is the allowlist), and which
-- of them its owner turned on. Removing the teammate removes its rows.
CREATE TABLE team_agent_stdio_servers (
    agent_user_id TEXT NOT NULL REFERENCES team_agents (user_id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (name ~ '^[a-z0-9-]{1,40}$'),
    description TEXT NOT NULL,
    enabled BOOLEAN NOT NULL DEFAULT false,
    PRIMARY KEY (agent_user_id, name)
);
