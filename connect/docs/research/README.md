# Research

## `vendor-auth.csv`

How each app Macro users connect through Pipedream authenticates, gathered
2026-10-30 by probing each vendor's MCP server ([`../probing.md`](../probing.md))
and reading its docs. `verified` says which.

`pipedream_connections` is Macro's count of Pipedream connections for the app
on 2026-10-30, from the production read replica's
`pipedream_mcp_connections` table. Re-measure with
`tooling/scripts/mcp_connection_usage.sh` (Macro side; needs an SSM port
forward to the replica, see the script's header).

`custom_oauth_app` is `yes` when Macro Connect needs its own OAuth app. One
row is misleading: Granola's MCP server supports CIMD and DCR (no own app);
only its REST API is API-key-only.

## Granola REST API takes no OAuth token

Checked 2026-11-22 for Macro's Granola sync, which reads
`https://public-api.granola.ai/v1` (`/notes`, `/notes/{id}/transcript`,
`/webhook-endpoints`). No OAuth grant a third party can get reaches it, so
Connect holds the user's key for it (`[api_key]` in Granola's `app.toml`).

- Granola's docs ([API keys](https://docs.granola.ai/help-center/sharing/integrations/personal-api.md),
  [Granola API](https://docs.granola.ai/help-center/sharing/integrations/granola-api.md))
  describe only `grn_` API keys, created in the app on Business or Enterprise
  plans. OAuth is described for MCP only.
- connect@'s dev grant (issuer `mcp-auth.granola.ai`, scope
  `mcp offline_access`) sent to `GET /v1/notes` and `GET /v1/webhook-endpoints`:
  401 `INVALID_API_KEY`, "Invalid API key format".
- `mcp-auth.granola.ai` advertises RFC 8693 token exchange. With Connect's CIMD
  client it refuses with "Public clients are not authorized to use this grant
  type"; with a confidential client registered by DCR, "The token exchange
  grant requires a first-party client".
- `public-api.granola.ai` serves no protected-resource or authorization-server
  metadata (404).

Re-check if Granola documents OAuth for its API; then the key goes.
