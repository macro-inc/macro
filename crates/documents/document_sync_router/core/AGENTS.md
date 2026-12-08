# document_sync_router_core

The domain: models, ports and services. No I/O. Family guide: [`document_sync_router`](../AGENTS.md).

## Map

- `envelope`: Encode/decode helpers for the multiplex envelope.
- `models`: Core types shared across the router.
- `ports`: Ports the router core depends on.
- `router`: The router core: one task owns this, so per-connection ordering is enforced by construction and no state needs…
