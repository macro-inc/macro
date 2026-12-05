# webhook

Outbound webhooks: management, Kafka event ingestion, FIFO SQS fan-out, tracked
HTTP delivery and the live SSE stream. [README.md](README.md) has the contract
(event names, filters, retry schedule, queue config, stream resuming, tracing
fields); read it before changing ingestion or delivery.

## Checks

- `cargo test -p webhook` (`SQLX_OFFLINE` unset).

## Gotchas

- A new ingestible event goes in `src/domain/ingestion.rs`, both
  `kafka_consumer.rs` and `kafka_stream_consumer.rs`, README's event table and
  its sentence in `src/domain/mcp/catalog.rs` (a test fails without one).
  Retry changes in `src/domain/delivery.rs` update README's schedule table.
- Private call notifications, password and agent mail events match only the
  addressed user's personal workspace and stream. `mail.changed` is for the web
  app and skipped here (`AgentMailWebhookEvent` leaves it out).
- `src/domain/blocked_address.rs` is the one blocked-address classifier, for
  validation and delivery; `src/outbound/address_guard.rs` enforces it at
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
- MCP Events subscriptions (`src/domain/mcp/`, README's "MCP Events
  subscriptions") match through the `mcp_event_subscription_event` index
  table; never match by scanning subscription rows. Filters stay exact (no
  free text or patterns) so delivery is deterministic. `enable-mcp-events`
  gates subscribing and every delivery, plus `enable-mcp-events-chatgpt`
  under ChatGPT's profile (README's "Rollout"); a new MCP
  Events path asks `McpEventsRollout` too, and treats unreadable as off.
