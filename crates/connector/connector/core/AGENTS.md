# connector_core

The domain: models, ports, provider parts and the definition format. No I/O.
Family guide: [`connector`](../AGENTS.md).

## Map

- `model`: The data the ports exchange.
- `ports::inbound`: What drives the core: `Connect`, `Connections`, `Proxy`, `HostedFlow`, `Housekeeping`.
- `ports::outbound`: What the core needs: transport, storage, keys, secrets, tokens, events, audit, clock, ids.
- `provider`: The parts a provider is built from, and the catalog that builds them.
- `provider_def`: A provider as data: the definition file format.
- `conventions`: The OAuth `state` shape and the issuing-client config key the pipelines, catalog and MCP share.
- `catalog`: `DefinitionCatalog`: checks definitions (`check`) and builds specs on use. `catalog::template` placeholders and value patterns; `call` host lock, signers, standard classify; `oauth` token endpoint, refreshers, RFC 7009; `connect` OAuth code, app install, forms; `github` installation tokens; `identify` JSON pointers; `sigv4`; `hooks` the hook registry (parts plus `token_request`); `alias` inheritance; `build` validation and the builder; MCP specs come from `crate::mcp::Mcp`.
- `mcp`: MCP authorization (spec 2026-07-28): `Mcp` builds specs for servers named by URL (`mcp:host/path`) and `mcp_oauth` definitions. `server_url` (canonical pasted URL), `challenge` (`WWW-Authenticate`), `discovery` (probe, RFC 9728 / 8414 metadata, cache), `client` (CIMD, else registry, else DCR with `put_if_absent`), `oauth` (PKCE, token requests), `connect`, `parts` (identify, host lock, signer, classify, refresh, revoke). `fakes` is the tests' fake MCP server and authorization server.
- `service`: `ConnectorService`, every inbound port: `call` (proxy pipeline), `connect` (begin and the hosted flow), `lifecycle` (list, get, disconnect), `housekeeping` (sweeps), `refresh` (the single-flight refresh), `metadata` (the CIMD documents, shared and partitioned); `testing` holds the unit tests' hand-made fakes.

## Gotchas

- A session's `FlowState` is the core's envelope (`service::connect::Kept`) around the connect method's own state: the `state` the last redirect carried (a callback must echo it before the method runs) and the last form (re-shown with a note when identify refuses a typed credential).
- Every refresh goes through `ConnectorService::refresh`: lock, re-read, reuse the row if its version moved, else refresh and compare-and-swap. Never call a `Refresher` elsewhere.

## Deployment notes

- Partitioned CIMD clients (`ServiceConfig::cimd_partitions`) get only a
  metadata document, at `/v1/oauth/clients/{partition}/client-metadata.json`,
  whose `redirect_uris` is the shared callback. There is no
  `/v1/oauth/callback/{partition}` route: a `redirect_uri` matters only on a
  new consent, and new consents use the shared callback and shared
  registrations; migrated grants on partitioned clients (paypal, webflow)
  refresh without a `redirect_uri`.
