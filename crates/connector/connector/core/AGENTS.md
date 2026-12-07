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
