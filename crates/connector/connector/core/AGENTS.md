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
- `catalog`: `DefinitionCatalog`: checks definitions (`check`) and builds specs on use. `catalog::template` placeholders and value patterns; `call` host lock, signers, standard classify; `oauth` token endpoint, refreshers, RFC 7009; `connect` OAuth code, app install, forms; `github` installation tokens; `identify` JSON pointers; `sigv4`; `hooks` the hook registry (parts plus `token_request`); `alias` inheritance; `build` validation and the builder; `mcp_route` stub routes until `crate::mcp` lands.
- `service`: `ConnectorService`, every inbound port: `call` (proxy pipeline), `connect` (begin and the hosted flow), `lifecycle` (list, get, disconnect), `housekeeping` (sweeps), `refresh` (the single-flight refresh), `metadata` (the CIMD document); `testing` holds the unit tests' hand-made fakes.

## Gotchas

- A session's `FlowState` is the core's envelope (`service::connect::Kept`) around the connect method's own state: the `state` the last redirect carried (a callback must echo it before the method runs) and the last form (re-shown with a note when identify refuses a typed credential).
- Every refresh goes through `ConnectorService::refresh`: lock, re-read, reuse the row if its version moved, else refresh and compare-and-swap. Never call a `Refresher` elsewhere.
