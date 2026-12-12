-- Before rekey_legacy_product_integration_ids: agents, standing approvals
-- and routines naming legacy product ids.
--
-- Agent 1 pins google_drive and google_docs (one `google` pin replaces
-- both) and linear (unchanged). Agent 2 pins google and google_sheets (the
-- product pin just goes). Agent 3 pins microsoft_onedrive.
INSERT INTO macro_user (id, username, email, stripe_customer_id)
VALUES ('00000000-0000-7000-8000-000000000001', 'owner', 'owner@example.com', 'cus_owner');

INSERT INTO "User" (id, email, macro_user_id)
VALUES ('macro|owner@example.com', 'owner@example.com', '00000000-0000-7000-8000-000000000001');

INSERT INTO bots (id, kind, name, handle, owner_user_id)
SELECT ('00000000-0000-7000-9000-' || lpad(to_hex(n), 12, '0'))::uuid, 'owned', 'agent ' || n,
       'agent-' || n, 'macro|owner@example.com'
FROM generate_series(1, 3) AS n;

INSERT INTO agent_mcp_servers (bot_id, app_slug, server_name, created_at) VALUES
    ('00000000-0000-7000-9000-000000000001', 'google_drive', 'Google Drive', '2026-01-01'),
    ('00000000-0000-7000-9000-000000000001', 'google_docs', 'Google Docs', '2026-01-02'),
    ('00000000-0000-7000-9000-000000000001', 'linear', 'Linear', '2026-01-03'),
    ('00000000-0000-7000-9000-000000000002', 'google', 'Google', '2026-01-01'),
    ('00000000-0000-7000-9000-000000000002', 'google_sheets', 'Google Sheets', '2026-01-02'),
    ('00000000-0000-7000-9000-000000000003', 'microsoft_onedrive', 'OneDrive', '2026-01-01');

-- One session with standing approvals for google_drive and google_docs (one
-- `google` approval replaces both), and for linear.
INSERT INTO agent_session (id, owner_id, bot_id, model, harness, workspace, for_warming)
VALUES ('00000000-0000-7000-a000-000000000001', 'macro|owner@example.com',
        '00000000-0000-7000-9000-000000000001', 'model', 'harness', 'workspace', false);

INSERT INTO agent_session_tool_standing_approval
    (agent_session_id, user_id, server_slug, tool_name, granted_by) VALUES
    ('00000000-0000-7000-a000-000000000001', 'macro|asker@example.com', 'google_drive', NULL, 'macro|owner@example.com'),
    ('00000000-0000-7000-a000-000000000001', 'macro|asker@example.com', 'google_docs', NULL, 'macro|owner@example.com'),
    ('00000000-0000-7000-a000-000000000001', 'macro|asker@example.com', 'linear', NULL, 'macro|owner@example.com');

-- Routines: one requiring google_drive, linear and google_sheets (one
-- `google` at the first place); one requiring only linear (untouched).
INSERT INTO scheduled_action (id, owner, name, kind, task, enabled, trigger_type, trigger_config)
VALUES
    ('00000000-0000-7000-b000-000000000001', 'macro|owner@example.com', 'drive routine', 'agent',
     '{"steps": [], "mcp_servers": [
         {"app_slug": "google_drive", "server_name": "Google Drive"},
         {"app_slug": "linear", "server_name": "Linear"},
         {"app_slug": "google_sheets", "server_name": "Google Sheets"}]}',
     false, 'once', '{"type": "once", "at": "2027-01-01T00:00:00Z"}'),
    ('00000000-0000-7000-b000-000000000002', 'macro|owner@example.com', 'linear routine', 'agent',
     '{"steps": [], "mcp_servers": [{"app_slug": "linear", "server_name": "Linear"}]}',
     false, 'once', '{"type": "once", "at": "2027-01-01T00:00:00Z"}');

CREATE TABLE rekey_pins_before AS SELECT * FROM agent_mcp_servers;
CREATE TABLE rekey_approvals_before AS SELECT * FROM agent_session_tool_standing_approval;
CREATE TABLE rekey_routines_before AS SELECT id, task FROM scheduled_action;
