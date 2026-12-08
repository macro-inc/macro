# passwords_core

The domain: models, ports and services. No I/O. Family guide: [`passwords`](../AGENTS.md).

## Map

- `agent`: Bounded agent vault: authenticated agent principal, closed secret projection, agent-only grant/approval policy…
- `models`: Validated vault identities and metadata; secret buffers erase themselves on drop.
- `ports`: Capabilities required by the vault; all authorization decisions remain in the service.
- `service`: Authorization, retry recovery and product policy independent of either persistence adapter.
- `trace_context`: W3C trace context carried through the credential request outbox, so delivering an event stays in the trace of…

## Checks

The default-off `test-utils` feature exposes the existing adapter benchmark
concurrency helper and a bridge to the existing private request predicate for
shared adapter fixtures. It adds no I/O dependencies; normal builds do not expose it.
