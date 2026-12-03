# soup_realtime

## What it is

Port and adapters for keeping cached Soup results live for Home, Recent and
Signal.

## Start here

- [`core/`](core/AGENTS.md): `soup_realtime_core`, the domain: models, ports and services. No I/O.
- [`inbound/`](inbound/AGENTS.md): `soup_realtime_inbound`, the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
- [`outbound/`](outbound/AGENTS.md): `soup_realtime_outbound`, the outbound adapters behind the core's ports: storage, queues and external clients.

## Scope

- Owns: nothing but the re-exports.
- Not here: everything else; it lives in the layer crates above.
