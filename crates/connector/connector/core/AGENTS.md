# connector_core

The domain: models, ports, provider parts and the definition format. No I/O.
Family guide: [`connector`](../AGENTS.md).

## Map

- `model`: The data the ports exchange.
- `ports::inbound`: What drives the core: `Connect`, `Connections`, `Proxy`, `HostedFlow`, `Housekeeping`.
- `ports::outbound`: What the core needs: transport, storage, keys, secrets, tokens, events, audit, clock, ids.
- `provider`: The parts a provider is built from, and the catalog that builds them.
- `provider_def`: A provider as data: the definition file format.
- `service`: `ConnectorService`, every inbound port: `call` (proxy pipeline), `connect` (begin and the hosted flow), `lifecycle` (list, get, disconnect), `housekeeping` (sweeps), `refresh` (the single-flight refresh), `metadata` (the CIMD document); `testing` holds the unit tests' hand-made fakes.

## Gotchas

- A session's `FlowState` is the core's envelope (`service::connect::Kept`) around the connect method's own state: the `state` the last redirect carried (a callback must echo it before the method runs) and the last form (re-shown with a note when identify refuses a typed credential).
- Every refresh goes through `ConnectorService::refresh`: lock, re-read, reuse the row if its version moved, else refresh and compare-and-swap. Never call a `Refresher` elsewhere.
