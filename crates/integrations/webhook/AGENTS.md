# webhook

## What it is

Part of the integrations feature — lets external systems subscribe to Macro
events. Outbound webhook management, Kafka event ingestion, FIFO SQS
fan-out, and tracked HTTP delivery. `README.md` has the full contract (event
names, filter semantics, delivery retry schedule, queue config) — read it
before changing ingestion or delivery behavior.

## Start here

- `core/src/ingestion.rs`: event matching (workspace/filter/id rules).
- `core/src/delivery.rs`: the delivery state machine and retry policy.
- `inbound/src/kafka_consumer.rs` / `kafka_stream_consumer.rs`: ingestion
  consumers for `macro.documents`, `macro.channels`, `macro.messages`,
  `macro.webhooks`, `macro.agent_sessions`, `macro.agent_session_lifecycle`,
  `macro.users`, `macro.call_notifications`, `macro.passwords`, and
  `macro.agent_mail`.
- `core/src/stream.rs` / `inbound/src/stream_router.rs`: the live SSE
  stream. `StreamFeed` keeps two minutes of events (shared `Arc`s) for
  clients that ask `resume=true` with a `Last-Event-ID` (`StreamCursor`);
  without `resume=true` the stream is live-only, as before. Heartbeats flow
  while the stream's Kafka consumer progresses (`kafka_stream_consumer.rs`,
  `kafka_util::progress`); a lagging resuming subscriber's stream ends. For a
  subscriber that is an agent teammate (`WebhookTeamAgentChecker`, once per
  stream), each delivery opens a `webhook.stream.deliver` span under the
  broker record's context and its SSE data adds that span's `traceparent`;
  nobody else gets one, and the persisted envelope never does. See README's "Live event stream and resuming".
- `inbound/src/worker.rs`: the SQS delivery worker.
- `outbound/src/http_delivery.rs`: signed HTTPS POST to the webhook endpoint.
- `core/src/blocked_address.rs`: the one blocked-address classifier, used by
  create/patch validation and outbound delivery. `outbound/src/address_guard.rs`
  is the connect-time resolver that enforces it; never add a second
  classifier or a preflight-only check.

## Scope

- Owns: webhook CRUD/validation, event ingestion matching, and delivery.
- Not here: the business events themselves — this crate only consumes them.

## Boundaries

- Core contracts: `agent_session_core`, `messages_core`, `channels_core`,
  `entity_access_core`, `documents_core`, and `macro_event_broker_core`.
- Existing logical dependencies pending inward owner adaptation: `agent_trigger`; the split alone does not prove purity. Document event contracts
  use Core with defaults disabled and schema only when selected; inbound
  retains its original normal Documents facade requests. The composition
  facade retains the original Call and Documents requests for ingestion without inbound,
  so every public feature path keeps its existing activation.
- The flat `password_events`, `user_events` and `agent_mail_events` contracts
  use the broker core.
  Keep their existing flat contract identities intact.
- Adapters use `kafka_util`, `rdkafka`, `rate_limit`, SQLx, HTTP, and SQS.
- Used by: `services/document_storage_service`, `crates/agents/macrod`.

## Recipes

- Add a new ingestible event: `core/src/ingestion.rs` (match rule) →
  `inbound/src/kafka_consumer.rs` and `kafka_stream_consumer.rs`
  (subscribe/decode) → README's event table. Private call notifications,
  password and agent mail events match only the addressed user's personal
  workspace and stream.
- Stream audiences: `StreamAudience` in `core/src/stream.rs`. `ContactsOf`
  (the user plus everyone who has the user in their directory) is decided per
  subscriber by one exact `WebhookContactChecker::is_contact(subscriber, user)`
  lookup (adapter over the contacts crate's `lookup_contact_ids` in
  `document_storage_service`, which follows the subscriber's
  `contacts-list-reads` flag); directories are directed, so keep the
  subscriber first. Never page a contact list in the stream.
  `user.picture_changed` uses `Any([ContactsOf, Workspace per user team])`,
  with teams resolved once per event in `kafka_stream_consumer.rs`.
- Change delivery retry behavior: `core/src/delivery.rs` → README's retry
  schedule table (keep them in sync).

## Checks

- `cargo test -p webhook_core --all-features`
- `cargo test -p webhook_inbound --all-features`
- `cargo test -p webhook_outbound --all-features` (`SQLX_OFFLINE` unset).
- `RUST_LOG=info,webhook=trace cargo run ...` for ingestion/delivery tracing
  (see README's Tracing section for span fields).

## Related

- Docs: `crates/integrations/webhook/README.md` · Rules: `.agents/rules/rust/architecture.md`
