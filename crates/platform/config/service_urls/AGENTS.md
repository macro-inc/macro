# service_urls

Typed per-environment URLs for every Macro service and gateway
(`service_url!` in `src/lib.rs`), with an `OVERRIDE_<NAME>` escape hatch. The
table is hand-copied to TypeScript; follow
[the config rule](../../../../.agents/rules/config-and-service-urls.md) for every
copy a new URL needs.

## Gotchas

- The override name derives from the struct name (`CalendarServiceUrl` →
  `OVERRIDE_CALENDAR_SERVICE_URL`); renaming a struct silently changes what
  override callers must set.
- `local` defaults are host ports, not Docker-network addresses; a service
  calling another from inside Docker needs an `OVERRIDE_*_URL` entry in
  `local_env.rs`, not a different `local` default.
- Cognition, scheduling, preview control and public MCP have distinct API base
  paths but share the agent harness process. Their direct local defaults use
  port 8101 with `/cognition`, `/scheduled-action`, `/preview`, and the MCP
  base at the root; gateway paths are unchanged.
- `McpPublicUrl` and `CognitionPublicUrl` keep the registered public OAuth
  identities; never substitute the internal API routes in callbacks.
- `McpChatgptServiceUrl` is the ChatGPT MCP Worker, a separate process; the
  harness's OAuth broker accepts its `/mcp` URL as a token resource.
- `ConnectorPublicUrl` and `ConnectorLegacyPublicUrl` are the connector
  service's registered OAuth identities (vendors hold its callback and CIMD
  URLs); the legacy one equals the public one except in dev.
  `ConnectorHostedUrl` (the origin the deployment is served on) equals the
  public one except in dev, whose deployment is served on
  `connector.dev.macro.com` behind dev's callback forward while its OAuth
  identity stays `connect.dev.macro.com`; a local run behind that forward
  overrides it.
