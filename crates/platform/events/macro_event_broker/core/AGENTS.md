# macro_event_broker_core

The domain: models, ports and services. No I/O. Family guide: [`macro_event_broker`](../AGENTS.md).

## Map

- `models`: Domain models: per-topic event traits, `Event`, `MacroEvent`, and error…
- `ports`: Port traits: the inbound and outbound boundaries of the broker.
- `service`: Service orchestration for producing and consuming typed events.
