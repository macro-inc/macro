# connector_core

The domain: models, ports, provider parts and the definition format. No I/O.
Family guide: [`connector`](../AGENTS.md).

## Map

- `model`: The data the ports exchange.
- `ports::inbound`: What drives the core: `Connect`, `Connections`, `Proxy`, `HostedFlow`, `Housekeeping`.
- `ports::outbound`: What the core needs: transport, storage, keys, secrets, tokens, events, audit, clock, ids.
- `provider`: The parts a provider is built from, and the catalog that builds them.
- `provider_def`: A provider as data: the definition file format.
- `conventions`: The OAuth `state` shape and the issuing-client config key.
- `mcp`: MCP authorization (spec 2026-07-28): `Mcp` builds specs for servers named by URL (`mcp:host/path`) and `mcp_oauth` definitions. `server_url` (canonical pasted URL), `challenge` (`WWW-Authenticate`), `discovery` (probe, RFC 9728 / 8414 metadata, cache), `client` (CIMD, else registry, else DCR with `put_if_absent`), `oauth` (PKCE, token requests), `connect`, `parts` (identify, host lock, signer, classify, refresh, revoke). `fakes` is the tests' fake MCP server and authorization server.
