# mcp_auth_proxy

Lets external MCP clients authenticate against Macro: an OAuth 2.1 Dynamic Client
Registration broker in front of FusionAuth (which lacks DCR), as a library mounted into
`agent_harness_service`. [README.md](README.md) is the security model; read the matching
section before touching `/register`, `/authorize`, `/token`, `/revoke` or user API keys.
The MCP tool surface is `services/agent_harness_service/src/public_mcp.rs` (it implements
the token minter port); see also [MCP surfaces](../../docs/architecture/mcp-surfaces.md).

## Recipes

- Redirect policy: `src/domain/redirect_uri.rs` → the README section →
  `DEFAULT_MCP_ALLOWED_REDIRECT_HOSTS` in `public_mcp.rs` only to skip consent for a vetted
  client (new HTTPS clients need nothing).
- Another MCP server: a `McpResource` variant → `access_token_for` in
  `src/domain/service.rs` → `public_mcp.rs` wiring → README.
- Mount with `mounted_mcp_router` so MCP doesn't override process readiness at `/health`.

## Checks

- `just rust-test -p mcp_auth_proxy --all-features` (needs a migrated local MacroDB).

## Gotchas

- Every broker route refuses `x-macro-code-execution` (403), and `validate_bearer` refuses
  a token that signs `agent_scope`: programs must never obtain an MCP grant.
- Never refuse an unrecognized `resource`: deployed clients send what they derive, and
  refusing breaks live grants on refresh.
- Never add an MCP client's host to FusionAuth's authorized origins
  (`infra/stacks/fusionauth-instance/origins.ts`); see README "Origin versus redirect URI".
- `/oauth/callback` requires the `__Host-macro_mcp_oauth` cookie; never drop the check or
  relax it to `SameSite=None`.
- A new `AuthorizeRequest` field needs a hidden input in `templates/consent.html` (the
  consent form re-posts the request).
- Never widen `RedirectUriPolicy::allows_manual_delivery` past characters inert in single
  quotes (the page builds a shell command).
- `client_id` is not a secret; every endpoint checks it against a live registration.
- Refresh tokens are bound by SHA-256 digest, rotate-before-drop, carrying their grant id;
  rotation copies it and refresh checks the revoked-grant marker, or `/revoke` misses
  rotated tokens.
- Keep FusionAuth-refused grants as `InvalidGrant` (400 `invalid_grant`); a 5xx makes
  clients retry a token that can never work.
- Redis is legacy: write new OAuth state to Postgres only. Remove
  `src/outbound/redis_cutover.rs` and `src/outbound/redis.rs` only after every environment
  has logged `backfilled MCP OAuth state from legacy Redis` from a deploy that started with
  no Redis-only replica running.
- Never change the `macro_kms` context `src/outbound/postgres/test.rs` pins.
- Spans carry only opaque ids (`McpCallerIds`), never the Macro user id.
- MCP accepts only a user's own API key (`x-macro-user-api-key`), rechecked per request;
  delegated account-manager keys are rejected.
