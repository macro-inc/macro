-- Agent permissions (crates/agent_permissions): which hand-written SDK methods
-- a person's agents may call without asking (allow), only after the person
-- says yes (ask), or never (deny).
--
-- A policy is an id and its sparse entries, owned by one person. Each person
-- points each agent they use at one of their policies (agent_policy); several
-- agents may share one policy, so a change applies to all of them. A session
-- has its own method entries, written by "allow in this session" answers.
-- Anything no entry covers resolves to a constant in code (allow).
--
-- Every table is new; the foreign keys to "User" and agent_session lock those
-- tables against writes only until this short file commits.
SET LOCAL lock_timeout = '5s';

-- Policies die with their owner.
CREATE TABLE agent_permission_policy (
    id uuid PRIMARY KEY,
    user_id text NOT NULL REFERENCES "User" (id) ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT now(),
    -- The target of agent_permission_agent_policy's owner check below.
    UNIQUE (user_id, id)
);

-- One policy's entries. `target_type` and `target` say what an entry covers:
-- every method of a kind ('kind', 'send'), every method of one SDK entity and
-- kind ('entity_kind', 'crm:read'), or one method as the program calls it
-- ('method', 'Task.rename'). The names come from the SDK's generated catalog
-- (crates/sdk_catalog); the service refuses a name it doesn't know.
CREATE TABLE agent_permission_policy_entry (
    policy_id uuid NOT NULL REFERENCES agent_permission_policy (id) ON DELETE CASCADE,
    target_type text NOT NULL CHECK (target_type IN ('kind', 'entity_kind', 'method')),
    target text NOT NULL CHECK (char_length(target) BETWEEN 1 AND 200),
    state text NOT NULL CHECK (state IN ('allow', 'ask', 'deny')),
    -- A person (anything), or an agent tightening (only toward deny).
    set_by text NOT NULL CHECK (set_by IN ('person', 'agent')),
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (policy_id, target_type, target)
);

-- Which of the person's policies an agent uses for them. `agent_id` is a bot
-- id with no foreign key: first-party agents (Macro included) have constant
-- ids and no bots row. Macro resolves through each person's own row like any
-- other agent. The composite key makes the policy the person's own.
CREATE TABLE agent_permission_agent_policy (
    user_id text NOT NULL REFERENCES "User" (id) ON DELETE CASCADE,
    agent_id uuid NOT NULL,
    policy_id uuid NOT NULL,
    -- When the agent was last pointed at this policy: the agent on a shared
    -- policy with the oldest row is the one the others follow.
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, agent_id),
    FOREIGN KEY (user_id, policy_id)
        REFERENCES agent_permission_policy (user_id, id) ON DELETE CASCADE
);

-- The agents sharing a policy, and the foreign key's cascade.
CREATE INDEX agent_permission_agent_policy_policy_idx
    ON agent_permission_agent_policy (policy_id);

-- One session's method entries, from "allow in this session" answers. They
-- outrank the agent's policy (they may be looser) and die with the session.
-- `user_id` is the person whose answer it was; only their resolution reads it.
CREATE TABLE agent_permission_session_entry (
    session_id uuid NOT NULL REFERENCES agent_session (id) ON DELETE CASCADE,
    user_id text NOT NULL REFERENCES "User" (id) ON DELETE CASCADE,
    method text NOT NULL CHECK (char_length(method) BETWEEN 1 AND 200),
    state text NOT NULL CHECK (state IN ('allow', 'ask', 'deny')),
    set_by text NOT NULL CHECK (set_by IN ('person', 'agent')),
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (session_id, user_id, method)
);

-- Deleting a person cascades through user_id.
CREATE INDEX agent_permission_session_entry_user_idx
    ON agent_permission_session_entry (user_id);
