-- The agent form used to save auto_accept_permissions = false for every agent
-- on a machine that required prompts, because "Always bypass" was hidden there.
-- That false was never a choice, and it kept the agent asking after the machine
-- allowed bypass. Clear it so the agent follows its machine. On these machines
-- NULL and false both prompt, so nothing changes at deploy. An agent that chose
-- "Always prompt" while its machine allowed bypass, on a machine turned off
-- since, loses that choice; it can't be told apart from a forced one.
-- About 400 rows in production (2026-12-07).
UPDATE agent_configs AS ac
SET auto_accept_permissions = NULL
FROM harnesses AS h
WHERE ac.harness_id = h.id
  AND h.deleted_at IS NULL
  AND NOT h.allow_permission_bypass
  AND ac.auto_accept_permissions = false;

COMMENT ON COLUMN agent_configs.auto_accept_permissions IS
    'Whether the agent''s sessions approve ACP permission requests without asking. NULL defers: managed runtimes (cursor, in-memory, sandboxed coder) auto-accept, and a macrod agent follows its harness''s allow_permission_bypass. false always prompts.';
