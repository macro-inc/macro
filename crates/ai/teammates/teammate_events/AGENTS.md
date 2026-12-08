# teammate_events

One durable, ordered log per agent teammate of the server-side events that
wake it. Producers emit in their own transaction; the agent's computer pulls
the log (`GET /computers/agents/me/events`) and acks it. Design:
`docs/architecture/macro-computers.md` (wake section).

## Scope

- Owns: the `TeammateEvent` catalog and per-kind `EventPolicy`, the pure
  `plan` (insert, coalesce, overflow, drop), `teammate_event` and
  `teammate_event_head`, and the commit `LISTEN` behind the long poll.
- Not here: carrying out wakes → `crates/ai/teammates/hosted_runtimes` (its
  `AgentWakeRequests` port, the overcommit pass); the routes →
  `services/agent_harness_service/src/computers/events.rs`.

## Gotchas

- Emit only with `TeammateEventWriter` inside the transaction that changes
  the producer's state; it takes the agent's head row lock until commit, so
  keep that transaction short. Take no `hosted_runtime` row lock before it
  (the wake takes that after the head row).
- Producers: `mail.received` from `agent_mailbox`'s `PgArrivalOutbox`
  (dedupe key `mail.received:<mailbox>:<message>`, emitted before its row).
- `seq` follows commit order but has holes where a coalesced row was
  replaced; readers page by `seq > after`, never by counting.
- Payloads carry ids, never content, and use plain ids: producers depend on
  this crate, never the reverse.
- A kind's wire name (`message.posted`) is the guest's contract; rename
  nothing. A kind this build can't read fails the read (no skip-and-ack).
- At 2,000 unacked events one `events.overflowed` marker is written, then
  events drop until the computer acks. Retention (7 days acked, 30 unacked)
  has no sweep yet.
