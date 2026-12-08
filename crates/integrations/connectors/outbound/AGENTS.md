# connectors_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`connectors`](../AGENTS.md).

## Map

- `app_directory`: The catalog's directory: the connector's apps and GitHub, with metadata shipped in `native_apps.json`.
- `connector`: The connector service (ConnectV2) as a source: connect flow in Redis, grants, signing key (KMS or local PEM), pushed grant events. One `/providers` entry is one OAuth client, one grant and one app (keyed by provider id, nothing hard-coded); its MCP servers are all dialed; a `missing_scope` refusal marks the grant, and the next connect merges the scopes into it (Grant Management `merge`).
- `connector_connections`: The connector source's connection rows.
- `composition`: Builds the services from configuration: the only constructor of the adapters.
- `fake`: A fake of the services over in-memory sources, for tests (feature `test-fakes`).
- `github_link`: GitHub, connected by the user's Macro account link.
- `guarded_http`: Address-guarded HTTP clients for user-chosen servers.
- `mcp_runtime`: The rmcp client the connectors dial with, and a user's MCP tools.
- `native`: MCP servers users connect to directly by URL.
- `overlays`: The overlay table, which says which old native rows are to an app.
- `signed_mcp`: MCP over the connector's proxy, each request signed as it is sent.
