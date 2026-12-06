-- Slack's flow swapped search:read for the granular Real-time Search scopes
-- (2026-12-05 19:59Z), and until search:read counted as covering them, token
-- export marked every older Slack grant needs_reauth (no reason) though
-- search.messages still serves it. Those grants come back: marked since the
-- swap, no reason, issued by Slack's API flow, and holding every scope the
-- flow asked for before it.
UPDATE connections
SET status = 'active', updated_at = now()
WHERE app_id = 'slack'
  AND status = 'needs_reauth'
  AND reauth_reason IS NULL
  AND oauth_issuer = 'connect:api'
  AND updated_at >= '2026-12-05 19:59:00+00'
  AND scopes @> ARRAY[
    'channels:history', 'channels:read', 'chat:write', 'groups:history',
    'groups:read', 'im:history', 'im:read', 'im:write', 'mpim:history',
    'mpim:read', 'mpim:write', 'reactions:write', 'search:read', 'users:read',
    'users:read.email'
  ]::text[];
