# webhook

Outbound webhooks: management, Kafka event ingestion, FIFO SQS fan-out, tracked
HTTP delivery and the live SSE stream. [README.md](README.md) has the contract
(event names, filters, retry schedule, queue config, stream resuming, tracing
fields); read it before changing ingestion or delivery. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p webhook_core -p webhook_inbound -p webhook_outbound` (`SQLX_OFFLINE` unset).

## Gotchas

- A new ingestible event goes in `core/src/ingestion.rs`, both
  `kafka_consumer.rs` and `kafka_stream_consumer.rs`, and README's event table.
  Retry changes in `core/src/delivery.rs` update README's schedule table.
- Private call notifications, password and agent mail events match only the
  addressed user's personal workspace and stream. `mail.changed` is for the web
  app and skipped here (`AgentMailWebhookEvent` leaves it out).
- `core/src/blocked_address.rs` is the one blocked-address classifier, for
  validation and delivery; `outbound/src/address_guard.rs` enforces it at
  connect time. Never add a second classifier or a preflight-only check.
- The stream keeps two minutes of events (`StreamFeed`) for `resume=true` with
  `Last-Event-ID`; without it the stream is live-only. Heartbeats flow while
  the stream's Kafka consumer progresses; a lagging resuming subscriber's
  stream ends.
- Only agent-teammate subscribers (`WebhookTeamAgentChecker`, once per stream)
  get a `webhook.stream.deliver` span under the broker record's context and its
  `traceparent` in the SSE data; the persisted envelope never does.
- `ContactsOf` is decided per subscriber by one exact
  `WebhookContactChecker::is_contact(subscriber, user)` lookup; directories are
  directed, so keep the subscriber first. Never page a contact list in the
  stream. `user.picture_changed` resolves the user's teams once per event.
