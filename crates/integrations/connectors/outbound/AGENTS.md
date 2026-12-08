# connectors_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`connectors`](../AGENTS.md).

## Map

- `app_directory`: The catalog's directories: the native catalog (overlaid apps and GitHub; metadata in `native_apps.json`), the hosted app directory, the two merged, and (`connector`) the ConnectV2 catalog with the per-user pick by flag.
- `connect_v2_flag`: The `connect-v2` rollout flag, read through a per-user cache.
- `connector`: The connector service (ConnectV2) as a source: connect flow in Redis, grants, signing key (KMS or local PEM), pushed grant events. One `/providers` entry is one OAuth client, one grant and one app (keyed by provider id, nothing hard-coded); its MCP servers are all dialed; a `missing_scope` refusal marks the grant, and the next connect merges the scopes into it (Grant Management `merge`). A vendor redirect on a proxied API call (a pre-signed download URL) is followed by `connector::redirects`: no Authorization or DPoP, at most 5 hops, https only, through `guarded_http`.
- `connector_connections`: The connector source's connection rows.
- `composition`: Builds the services from configuration: the only constructor of the adapters.
- `fake`: A fake of the services over in-memory sources, for tests (feature `test-fakes`).
- `github_link`: GitHub, connected by the user's Macro account link.
- `guarded_http`: Address-guarded HTTP clients for user-chosen servers.
- `hosted_connections`: The table hosted sources keep their connections in.
- `mcp_runtime`: The rmcp client the connectors dial with, and a user's MCP tools.
- `nango`: Nango Cloud as a source, read only flag on for its allowlist (`NangoApps`, each app over or under the connector; runbook `docs/runbooks/nango.md`): connect sessions, its own `nango_connections` rows (never `pipedream_mcp_connections`, whose replace would take a Pipedream row), API through Nango's proxy only under each app's `api_base`, MCP through agent sessions pinned to the connection (`tools.json`), cached per process until 10 minutes before expiry.
- `native`: MCP servers users connect to directly by URL.
- `overlays`: The overlay table, for the domain's catalog.
- `pipedream`: Pipedream as a source of connections.
- `signed_mcp`: MCP over the connector's proxy, each request signed as it is sent.
