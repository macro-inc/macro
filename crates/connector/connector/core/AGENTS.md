# connector_core

The domain: models, ports, provider parts and the definition format. No I/O.
Family guide: [`connector`](../AGENTS.md).

## Map

Submodules are listed in each module's `//!` docs.

- `model`: The data the ports exchange.
- `ports::inbound`: What drives the core: `Connect`, `Connections`, `Proxy`, `HostedFlow`, `Housekeeping`.
- `ports::outbound`: What the core needs: transport, storage, keys, secrets, tokens, events, audit, clock, ids.
- `provider`: The parts a provider is built from, and the catalog trait.
- `provider_def`: A provider as data: the definition file format.
- `conventions`: The OAuth `state` shape, the issuing-client config key, the `confirm` landing parameter and `session_tag`.
- `catalog`: `DefinitionCatalog`: checks definitions and builds specs from them.
- `mcp`: MCP authorization: specs for servers named by URL and `mcp_oauth` definitions.
- `service`: `ConnectorService`, the pipelines behind every inbound port.

## Gotchas

- A session's `FlowState` is the core's envelope (`service::connect::Kept`) around the method's state: the `state` a callback must echo (consumed before the method runs), the last form, and, once the method is done, the parked grant (`connect::parked`) waiting for `Connect::confirm`, which spends it. Nothing is stored before `confirm`; spans and logs name a session only by `conventions::session_tag`.
- Refresh only through `ConnectorService::refresh` (lock, re-read, reuse a moved row, else refresh and compare-and-swap); never call a `Refresher` elsewhere.
- Status writes and `set_state` have no compare-and-swap: `needs_reauth` re-reads the version first, and `complete`/`fail` treat a lost `finish` as done. Small races remain; see `service::refresh` and `service::connect`. `confirm` spends the parked grant with `SessionRepo::swap_state`, so it works once even under a race.

## Deployment notes

- `ServiceConfig::hosted_origin` moves only the hosted page link
  `Connect::begin` returns; the callback, CIMD client ID, documents and
  `/installed` stay on the public and alias origins. Set behind dev's
  state forward: dev's deployment (`https://connector.dev.macro.com`) and a
  local run; `None` in prod.
- Partitioned CIMD clients (`ServiceConfig::cimd_partitions`) get only a
  metadata document; there is no `/v1/oauth/callback/{partition}` route. New
  consents use the shared callback and registrations; migrated grants on
  partitioned clients (paypal, webflow) refresh without a `redirect_uri`.

## Checks

- `cargo test -p connector_core`; surviving mutants and known test gaps: [`MUTANTS.md`](MUTANTS.md).
