-- The agent and model a user's new conversations start on, one pair per
-- composer mode. A missing row, or a NULL agent, is no default for that mode.
-- A NULL model with an agent follows the agent's own default model.

-- The foreign key locks "User" against writes until commit; don't queue
-- behind a long transaction on it.
SET LOCAL lock_timeout = '5s';

CREATE TABLE user_agent_defaults (
    user_id TEXT PRIMARY KEY REFERENCES "User"("id") ON DELETE CASCADE,
    chat_agent_id TEXT,
    chat_model TEXT,
    code_agent_id TEXT,
    code_model TEXT,
    modified_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT user_agent_defaults_chat_model_needs_agent
        CHECK (chat_model IS NULL OR chat_agent_id IS NOT NULL),
    CONSTRAINT user_agent_defaults_code_model_needs_agent
        CHECK (code_model IS NULL OR code_agent_id IS NOT NULL)
);
