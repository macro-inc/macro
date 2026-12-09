# connectors_outbound

The outbound adapters behind the core's ports: storage, queues, external clients. Family guide: [`connectors`](../AGENTS.md).

## Map

- `app_directory`: The catalog's directories: the native catalog (overlaid apps and GitHub; metadata in `native_apps.json`), the hosted app directory, the two merged, the offline catalog (native plus Pipedream's greyed-out snapshot, `pipedream_apps.json`) switched per user by the outage flag, and (`connector`) the ConnectV2 catalog with the per-user pick by flag.
- `composio`: Composio as a source; apps from its auth configs (`docs/runbooks/composio.md`).
- `connect_v2_flag`: The `connect-v2`, `nango` and `composio` flags, one per-user cache.
- `connector`: The connector service (ConnectV2) as a source: connect flow in Redis, grants, signing key (KMS or local PEM), pushed grant events. One `/providers` entry is one OAuth client, one grant, one app; its MCP servers are all dialed; a `missing_scope` refusal marks the grant, and the next connect merges the scopes into it (Grant Management `merge`). A vendor redirect on a proxied API call (a pre-signed URL) is followed by `connector::redirects`: no Authorization or DPoP, at most 5 hops, https only, through `guarded_http`.
- `connector_connections`: The connector source's connection rows.
- `composition`: Builds the services from configuration: the only constructor of the adapters.
- `fake`: A fake of the services over in-memory sources, for tests (feature `test-fakes`).
- `github_link`: GitHub, connected by the user's Macro account link.
- `guarded_http`: Address-guarded HTTP clients for user-chosen servers.
- `hosted_connections`: The table hosted sources keep their connections in.
- `mcp_runtime`: The rmcp client connectors dial, and a user's MCP tools.
- `nango`: Nango Cloud as a source; apps from its integrations (`docs/runbooks/nango.md`): its own `nango_connections` rows, API through Nango's proxy under each provider's base, MCP through agent sessions cached per process, dropped when a call fails (`Upstream::reporting_failures_to`).
- `hosted_apps`: Nango's and Composio's app ids, app-list cache and one-source-per-app rule.
- `native`: MCP servers users connect to by URL.
- `overlays`: The overlay table, for the domain's catalog.
- `pipedream`: Pipedream as a source. A 5xx, 429 or unanswered call (token fetch too) gets an `upstream_error::UpstreamError` (kept by `reported`), answered 503 (`ConnectorsError::Upstream`) named for the app where the route knows it (`connectors_inbound::outage`), never Pipedream; `FakeConnectors::with_pipedream_down` stands one in.
- `pipedream_outage_flag`: The Pipedream outage switch (`pipedream-outage-banner`), read through a per-user cache, shared by the catalog and the Pipedream source: while it is on for a user, nothing calls Pipedream for them (connect, dial and calls fail at once as an `UpstreamError`; remove skips revoking).
- `signed_mcp`: MCP over the connector's proxy, each request signed when sent.
