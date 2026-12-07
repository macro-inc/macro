# macro_event_broker

Typed publish and consume over Macro's Kafka event topics, ports and adapters
(`src/lib.rs` maps the crate; `examples/` run). Topics are defined in
`macro_event_topics`; payload shapes in each producing crate. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p macro_event_broker_core -p macro_event_broker_inbound -p macro_event_broker_outbound` (`SQLX_OFFLINE` unset).

## Gotchas

- `EventBrokerError::TooLarge` is a record over Kafka's size limit, which no retry delivers; other failed deliveries are `Publish` or `PublishTimeout`.
- `MacroEventBrokerService` counts every `send_event` in the OTel counter
  `event_broker.publishes` (`topic`, `event_type`, `outcome`), read by the
  Search freshness dashboard. `event_type` is the payload's `event_type` tag; an
  externally tagged enum (the calendar topic's) has none. Tests pass a meter to
  `with_meter`.
- `Event` constructors stamp `agent_correlation_id`, `routine_id` and
  `agent_verb` from `agent_correlation::context` (omitted when absent). Build
  events inside the request's task, or `agent_correlation::context::capture`
  the work you spawn; otherwise a routine's own writes can re-trigger it.
- `TopicEvent` requires `event_access::EventAccess` (supertrait, no default):
  every topic event declares whether it leaves Macro
  (`crates/platform/events/event_access/ACCESS_MODEL.md`).
- Use `NoopMacroEventBroker` in tests and configs without Kafka, never a
  hand-rolled in-memory broker.
- The default feature `outbound` brings the Kafka adapters; `schema`-only
  consumers of the models build without it.
