# connectors_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`connectors`](../AGENTS.md).

## Map

- `app_directory`: The catalog's directories: the native catalog (overlaid apps, GitHub, Connect's apps; metadata in `native_apps.json`), the hosted app directory, and the two merged.
- `composition`: Builds the services from configuration: the only constructor of the adapters.
- `fake`: A fake of the services over in-memory sources, for tests (feature `test-fakes`).
- `github_link`: GitHub, connected by the user's Macro account link.
- `guarded_http`: Address-guarded HTTP clients for user-chosen servers.
- `hosted_connections`: The table both hosted sources keep their connections in.
- `connector`: The connector service (Macro Connect) as a source of connections, Macro being its OAuth client; `connector::signing` is the one signing-key trait's KMS and local-file keys.
- `macro_connect_flag`: The Macro Connect rollout flag, read through a per-user cache.
- `signed_mcp`: An rmcp HTTP client that signs each request (DPoP to the connector); chat and the egress proxy use it.
- `mcp_runtime`: The rmcp client the connectors dial with, and a user's MCP tools.
- `native`: MCP servers users connect to directly by URL.
- `overlays`: The overlay table, for the domain's catalog.
- `pipedream`: Pipedream as a source of connections.
