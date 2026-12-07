# connectors_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`connectors`](../AGENTS.md).

## Map

- `app_directory`: The catalog's directory over the hosted app directory.
- `composition`: Builds the services from configuration: the only constructor of the adapters.
- `connector_connections`: The table the connector service's connections are indexed in.
- `connector_service`: The connector service as a source: Macro's hosted connections.
- `connector_tokens`: Minting connector tokens, cached per subject.
- `fake`: A fake of the services over in-memory sources, for tests (feature `test-fakes`).
- `github_link`: GitHub, connected by the user's Macro account link.
- `guarded_http`: Address-guarded HTTP clients for user-chosen servers.
- `hosted_connections`: The table both hosted sources keep their connections in.
- `macro_connect`: Macro Connect as a source of connections.
- `macro_connect_flag`: The Macro Connect rollout flag, read through a per-user cache.
- `mcp_runtime`: The rmcp client the connectors dial with, and a user's MCP tools.
- `native`: MCP servers users connect to directly by URL.
- `overlays`: The overlay table, for the domain's catalog.
- `pipedream`: Pipedream as a source of connections.
