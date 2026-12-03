# soup_realtime

## What it is

Keeps cached Soup results live in Home, Recent, and Signal.

## Start here

- [`core/`](core/AGENTS.md): `soup_realtime_core`, the domain: models, ports and services. No I/O.
- [`inbound/`](inbound/AGENTS.md): `soup_realtime_inbound`, Kafka listeners for source events and recipient-targeted updates.
- [`outbound/`](outbound/AGENTS.md): `soup_realtime_outbound`, the outbound adapters behind the core's ports: storage, queues and external clients.
