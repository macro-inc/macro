# macro_event_broker

## What it is

Belongs to shared infrastructure: a Kafka-backed event broker,
ports-and-adapters style, giving services a typed publish/consume API over
Macro's event topics.

## Start here

- `core/src/lib.rs`: event envelopes, ports, and typed publish and consume services.
- `inbound/src/kafka_event_consumer.rs`: grouped subscriptions and independent
  topic assignments.
- `outbound/src/kafka_event_publisher.rs`: Kafka publication.
- `outbound/src/spawner.rs`: `GlobalSpawner`, the Tokio task-spawning adapter.

## Scope

- Owns: the publish/consume abstraction and Kafka wiring for Macro's event
  topics.
- Not here: topic definitions (those live in `macro_event_topics`) or
  per-domain event payload shapes (defined by each producing crate).

## Boundaries

- `macro_event_broker_core` owns the same envelopes, ports, services and
  `declare_topics!`; model consumers use it directly without Kafka features.
- `TrackedSpawner` wraps the composition root's existing `TaskTracker` clone.
  Keep the original tracker for close/wait; do not create another tracker.
- `KafkaMessage<M>` owns the original Kafka record and implements the core's
  `MessageParts` port. Its `Deref` exposes that record to metadata, commit and
  trace helpers without copying payloads or headers.
- The Kafka adapters use `kafka_util`, while the core depends on
  `macro_event_topics` and `agent_correlation`.
- Used by: crates and services that publish or consume Macro events
  (`agent_session`, `agent_trigger`, `activity`, `bots`, `calendar_events`,
  `channels`, `chat`, `crm`, `databases`, `documents`, ...).

## Checks

- `cargo test -p macro_event_broker_core` for event, trace and service policy.
- `cargo test -p macro_event_broker_inbound -p macro_event_broker_outbound`
  for Kafka and runtime adapter tests.

## Gotchas

- `MacroEventBrokerService` counts every `send_event` in the OTel counter
  `event_broker.publishes` (`topic`, `event_type`, `outcome`: `published`,
  `failed`, `timed_out`, `unserializable`, `cancelled`), read by the Search
  freshness dashboard. `event_type` is the payload's `event_type` tag, which the
  publisher port also receives for its span; an externally tagged event enum
  (the calendar topic's) has none. Tests pass a meter through `with_meter`.
- `Event` constructors stamp `agent_correlation_id` and `routine_id` from
  `agent_correlation::context` (omitted from the wire when absent). Build
  events inside the request's task, or `agent_correlation::context::capture`
  the work you spawn; otherwise a routine's own writes can re-trigger it.
- `NoopMacroEventBroker` exists for tests/local configs without Kafka — don't
  reach for a hand-rolled in-memory broker instead.

## Related

- Rules: `.agents/rules/rust/architecture.md` (CS-51/CS-52 hexagonal layering)

- Event constructors capture request-local agent correlation and display verb into the envelope; restore both before downstream mutations and capture both before spawning work.
