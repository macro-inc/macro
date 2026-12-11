# document_sync_router

Document sync routing hosted by DSS at `/sync/ws`: each authenticated
WebSocket owns a router and its downstream connections. There is no separate
service, Redis subscriber or Pulumi stack, and each DSS replica handles only
its own sockets. `services/sync_service` validates each document-scoped token
and owns CRDT state; browser envelopes come from
`services/sync_service/bebop/schema.bop`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- Preserve inner chunk framing byte-for-byte. A full queue closes its route or
  socket and triggers resync; never drop a chunk and continue the stream.
- Inbound messages are capped at 1 MiB; downstream queues share an 8 MiB
  budget per session, held through the write. Never raise count limits
  without checking the byte bound.
- Select the Rustls provider explicitly in the downstream connector:
  workspace features enable both, so automatic selection panics on `wss://`.
- Dropping a downstream route cancels its task, including pending dials and
  writes.
- Deploy the updated DSS before enabling PostHog `sync-via-gateway`;
  locally, turn it on in the stack's flagPig dashboard.

## Checks

- After dependency changes, regenerate and check `cargo x deps`.
