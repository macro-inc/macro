-- Puts back what rekey_legacy_product_integration_ids changed, from its
-- record in legacy_product_rekey: the integration pins and standing
-- approvals it added go, the product ones it removed come back (unless their
-- agent or session has gone since), and each routine it rewrote gets its old
-- task back if it is still as the migration left it.

SET LOCAL lock_timeout = '5s';

DELETE FROM agent_mcp_servers AS pin
USING legacy_product_rekey AS rekey
WHERE rekey.table_name = 'agent_mcp_servers'
  AND rekey.change = 'added'
  AND pin.bot_id = (rekey.after ->> 'bot_id')::uuid
  AND pin.app_slug = rekey.after ->> 'app_slug';

INSERT INTO agent_mcp_servers (bot_id, app_slug, server_name, created_at)
SELECT restored.bot_id, restored.app_slug, restored.server_name, restored.created_at
FROM legacy_product_rekey AS rekey,
     jsonb_populate_record(NULL::agent_mcp_servers, rekey.before) AS restored
WHERE rekey.table_name = 'agent_mcp_servers'
  AND rekey.change = 'removed'
  AND EXISTS (SELECT 1 FROM bots WHERE bots.id = restored.bot_id)
ON CONFLICT (bot_id, app_slug) DO NOTHING;

DELETE FROM agent_session_tool_standing_approval AS approval
USING legacy_product_rekey AS rekey
WHERE rekey.table_name = 'agent_session_tool_standing_approval'
  AND rekey.change = 'added'
  AND approval.agent_session_id = (rekey.after ->> 'agent_session_id')::uuid
  AND approval.user_id = rekey.after ->> 'user_id'
  AND approval.server_slug = rekey.after ->> 'server_slug'
  AND approval.tool_name IS NOT DISTINCT FROM rekey.after ->> 'tool_name';

INSERT INTO agent_session_tool_standing_approval
    (agent_session_id, user_id, server_slug, tool_name, granted_by, created_at)
SELECT restored.agent_session_id, restored.user_id, restored.server_slug,
       restored.tool_name, restored.granted_by, restored.created_at
FROM legacy_product_rekey AS rekey,
     jsonb_populate_record(NULL::agent_session_tool_standing_approval, rekey.before) AS restored
WHERE rekey.table_name = 'agent_session_tool_standing_approval'
  AND rekey.change = 'removed'
  AND EXISTS (SELECT 1 FROM agent_session WHERE agent_session.id = restored.agent_session_id)
ON CONFLICT (agent_session_id, user_id, server_slug, (COALESCE(tool_name, ''))) DO NOTHING;

UPDATE scheduled_action AS action
SET task = rekey.before -> 'task'
FROM legacy_product_rekey AS rekey
WHERE rekey.table_name = 'scheduled_action'
  AND rekey.change = 'rewritten'
  AND action.id = (rekey.before ->> 'id')::uuid
  AND action.task = rekey.after -> 'task';

DROP TABLE legacy_product_rekey;
