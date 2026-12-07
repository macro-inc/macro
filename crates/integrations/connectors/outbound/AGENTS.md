# connectors_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`connectors`](../AGENTS.md).

## Map

- `app_directory`: The catalog's directory over the connector service's catalog.
- `composition`: Builds the services from configuration: the only constructor of the adapters.
- `connector_connections`: The table the connector service's connections are indexed in.
- `connector_service`: The connector service as a source: Macro's hosted connections.
- `connector_tokens`: Minting connector tokens, cached per subject: with the KMS key `CONNECTOR_TOKEN_KMS_KEY_ID` (a bare key id, the `kid` the service trusts) hosted, a local PEM key otherwise; both refuse startup.
- `fake`: A fake of the services over in-memory sources, for tests (feature `test-fakes`); `over_connector_service` builds them over the connector service source and any inbound ports (the service's real core in tests).
- `github_link`: GitHub, connected by the user's Macro account link.
- `guarded_http`: Address-guarded HTTP clients for user-chosen servers.
- `mcp_runtime`: The rmcp client the connectors dial with, and a user's MCP tools.
- `native`: MCP servers users connect to directly by URL.
- `overlays`: The overlay table, for the domain's catalog.
- `rollout_flag`: The connector service's rollout flag, read through a per-user cache.
