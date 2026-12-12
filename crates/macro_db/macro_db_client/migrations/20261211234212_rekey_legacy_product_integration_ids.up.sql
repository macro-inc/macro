-- Products are folded into their integrations: an integration is one id, and
-- nothing pins, approves or requires a product (`google_drive`,
-- `microsoft_onedrive`, ...) on its own any more. This re-keys what was
-- stored under a legacy product id to its integration (`google`,
-- `microsoft`), the table in code being
-- `integrations_core::models::LEGACY_PRODUCTS`:
--
-- - agent_mcp_servers: an agent's pinned app. A product pin becomes a pin of
--   its integration, unless the agent already pins it (then the product pin
--   just goes); several products of one integration become one pin.
-- - agent_session_tool_standing_approval: "don't ask again" for a connected
--   app, the same way.
-- - scheduled_action.task: a routine's required apps (`mcp_servers`), each
--   integration once.
--
-- Safe with the code already running: integration ids are what that code
-- connects, lists and dials (a product was only ever served by its
-- integration's connection), and new code reads any product id written
-- meanwhile as its integration. Every changed row is recorded in
-- legacy_product_rekey so the down migration can put it back. The tables
-- are small (one row per pin, standing approval or routine) and the filters
-- touch only rows naming a product.

SET LOCAL lock_timeout = '5s';

CREATE TABLE legacy_product_rekey (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- The table the row is in.
    table_name text NOT NULL,
    -- added: a row this migration inserted; removed: a row it deleted;
    -- rewritten: a row it changed in place (scheduled_action).
    change text NOT NULL CHECK (change IN ('added', 'removed', 'rewritten')),
    -- The row before (removed, rewritten) and after (added, rewritten).
    before jsonb,
    after jsonb,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TEMPORARY TABLE legacy_product (
    product text PRIMARY KEY,
    integration text NOT NULL,
    integration_name text NOT NULL
) ON COMMIT DROP;

INSERT INTO legacy_product (product, integration, integration_name) VALUES
    ('google_docs', 'google', 'Google'),
    ('google_drive', 'google', 'Google'),
    ('google_sheets', 'google', 'Google'),
    ('microsoft_bookings', 'microsoft', 'Microsoft'),
    ('microsoft_entra-id', 'microsoft', 'Microsoft'),
    ('microsoft_excel', 'microsoft', 'Microsoft'),
    ('microsoft_onedrive', 'microsoft', 'Microsoft'),
    ('microsoft_onenote', 'microsoft', 'Microsoft'),
    ('microsoft_sharepoint', 'microsoft', 'Microsoft');

-- Agents' pins.
WITH pinned AS (
    SELECT pin.bot_id, pin.app_slug, pin.created_at,
           legacy.integration, legacy.integration_name
    FROM agent_mcp_servers AS pin
    JOIN legacy_product AS legacy ON legacy.product = pin.app_slug
),
added AS (
    INSERT INTO agent_mcp_servers (bot_id, app_slug, server_name, created_at)
    SELECT DISTINCT ON (bot_id, integration)
           bot_id, integration, integration_name, created_at
    FROM pinned
    ORDER BY bot_id, integration, created_at, app_slug
    ON CONFLICT (bot_id, app_slug) DO NOTHING
    RETURNING to_jsonb(agent_mcp_servers.*) AS after
),
removed AS (
    DELETE FROM agent_mcp_servers AS pin
    USING pinned
    WHERE pin.bot_id = pinned.bot_id AND pin.app_slug = pinned.app_slug
    RETURNING to_jsonb(pin.*) AS before
)
INSERT INTO legacy_product_rekey (table_name, change, before, after)
SELECT 'agent_mcp_servers', 'added', NULL, after FROM added
UNION ALL
SELECT 'agent_mcp_servers', 'removed', before, NULL FROM removed;

-- Standing approvals of a whole connected app.
WITH approved AS (
    SELECT approval.agent_session_id, approval.user_id, approval.server_slug,
           approval.tool_name, approval.granted_by, approval.created_at,
           legacy.integration
    FROM agent_session_tool_standing_approval AS approval
    JOIN legacy_product AS legacy ON legacy.product = approval.server_slug
),
added AS (
    INSERT INTO agent_session_tool_standing_approval
        (agent_session_id, user_id, server_slug, tool_name, granted_by, created_at)
    SELECT DISTINCT ON (agent_session_id, user_id, integration, COALESCE(tool_name, ''))
           agent_session_id, user_id, integration, tool_name, granted_by, created_at
    FROM approved
    ORDER BY agent_session_id, user_id, integration, COALESCE(tool_name, ''), created_at
    ON CONFLICT (agent_session_id, user_id, server_slug, (COALESCE(tool_name, ''))) DO NOTHING
    RETURNING to_jsonb(agent_session_tool_standing_approval.*) AS after
),
removed AS (
    DELETE FROM agent_session_tool_standing_approval AS approval
    USING approved
    WHERE approval.agent_session_id = approved.agent_session_id
      AND approval.user_id = approved.user_id
      AND approval.server_slug = approved.server_slug
      AND approval.tool_name IS NOT DISTINCT FROM approved.tool_name
    RETURNING to_jsonb(approval.*) AS before
)
INSERT INTO legacy_product_rekey (table_name, change, before, after)
SELECT 'agent_session_tool_standing_approval', 'added', NULL, after FROM added
UNION ALL
SELECT 'agent_session_tool_standing_approval', 'removed', before, NULL FROM removed;

-- Routines' required apps: each product read as its integration, each
-- integration kept once, at its first place.
WITH naming AS (
    SELECT action.id, action.task
    FROM scheduled_action AS action
    WHERE jsonb_typeof(action.task -> 'mcp_servers') = 'array'
      AND EXISTS (
          SELECT 1
          FROM jsonb_array_elements(action.task -> 'mcp_servers') AS server
          JOIN legacy_product AS legacy ON legacy.product = server ->> 'app_slug')
),
rewritten AS (
    SELECT naming.id, naming.task AS before,
           jsonb_set(naming.task, '{mcp_servers}', (
               SELECT COALESCE(jsonb_agg(kept.server ORDER BY kept.position), '[]'::jsonb)
               FROM (
                   SELECT DISTINCT ON (renamed.identity)
                          renamed.server, renamed.position
                   FROM (
                       SELECT CASE
                                  WHEN legacy.product IS NULL THEN element.value
                                  ELSE element.value
                                       || jsonb_build_object(
                                              'app_slug', legacy.integration,
                                              'server_name', legacy.integration_name)
                              END AS server,
                              COALESCE(legacy.integration, element.value ->> 'app_slug',
                                       'position:' || element.position) AS identity,
                              element.position
                       FROM jsonb_array_elements(naming.task -> 'mcp_servers')
                            WITH ORDINALITY AS element(value, position)
                       LEFT JOIN legacy_product AS legacy
                              ON legacy.product = element.value ->> 'app_slug'
                   ) AS renamed
                   ORDER BY renamed.identity, renamed.position
               ) AS kept
           )) AS after
    FROM naming
),
updated AS (
    UPDATE scheduled_action AS action
    SET task = rewritten.after
    FROM rewritten
    WHERE action.id = rewritten.id AND action.task = rewritten.before
    RETURNING jsonb_build_object('id', action.id, 'task', rewritten.before) AS before,
              jsonb_build_object('id', action.id, 'task', rewritten.after) AS after
)
INSERT INTO legacy_product_rekey (table_name, change, before, after)
SELECT 'scheduled_action', 'rewritten', before, after FROM updated;
