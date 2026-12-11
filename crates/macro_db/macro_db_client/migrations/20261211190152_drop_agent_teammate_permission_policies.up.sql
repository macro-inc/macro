-- Agent teammates are members people message, not agents: they have no
-- permissions policy. Drop any they got before the API refused them: an
-- agent bound to an agent teammate's computer (as `harness_team_agent` in
-- crates/ai/cloud_agents/harnesses reads it), and policies owned by an agent
-- teammate's own account. The tables are days old and small; each statement
-- touches only their rows.

DELETE FROM agent_permission_agent_policy AS pointer
USING agent_configs AS config, harnesses AS harness
WHERE config.bot_id = pointer.agent_id
  AND harness.id = config.harness_id
  AND harness.computer_id IS NOT NULL
  AND (
    EXISTS (
        SELECT 1 FROM hosted_runtime AS computer
        WHERE computer.id = harness.computer_id
          AND computer.agent_user_id IS NOT NULL
    )
    OR EXISTS (
        SELECT 1 FROM computer_reservation AS reservation
        WHERE reservation.id = harness.computer_id
          AND reservation.agent_user_id IS NOT NULL
    )
  );

-- Policies owned by an agent teammate's account (their pointers and entries
-- cascade).
DELETE FROM agent_permission_policy AS policy
USING team_agents AS teammate
WHERE teammate.user_id = policy.user_id;

DELETE FROM agent_permission_session_entry AS entry
USING team_agents AS teammate
WHERE teammate.user_id = entry.user_id;
