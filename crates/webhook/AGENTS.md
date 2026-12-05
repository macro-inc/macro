# webhook

Outbound webhooks: management, Kafka event ingestion, FIFO SQS fan-out and
tracked HTTP delivery. [README.md](README.md) has the contract (event names,
filters, retry schedule, queue config, tracing fields); read it before changing
ingestion or delivery. Normalization, filters, the event catalog and union,
webhook lifecycle event types and the live SSE stream live in
`crates/event_stream`; who receives each event is its `EventAccess`
(`crates/event_access/ACCESS_MODEL.md`).

## Checks

- `cargo test -p webhook` (`SQLX_OFFLINE` unset).

## Gotchas

- A new ingestible family follows `crates/event_stream/AGENTS.md` ("Make a
  family public"): ingestion needs only its `ingest_public_event` arm in
  `src/inbound/kafka_consumer.rs` and README's event table. A new `Audience`
  class needs its workspace mapping in `src/domain/ingestion.rs`.
- Retry changes in `src/domain/delivery.rs` update README's schedule table.
- A new or widened webhook can miss events for up to 5 s (`INTEREST_TTL`,
  `src/domain/interest.rs`): ingestion caches whether any webhook names an event.
- Preview events and wildcard matches (`*` included, unlike live streams) need
  the creator's `public-event-stream` flag (`admitted_webhooks`); wildcard
  syntax is validated only for a flagged creator.
- Team-workspace webhooks match only when the team itself holds access, and
  only while their creator is a member (and, for CRM records, may see them):
  `teams_with_access`, `creator_member_gated`, `crm_gated`.
- `Recipient`, `Owner` and `Snapshot` audiences (private call notifications,
  password and agent mail events) match only personal workspaces.
- `src/domain/blocked_address.rs` is the one blocked-address classifier, for
  validation and delivery; `src/outbound/address_guard.rs` enforces it at
  connect time. Never add a second classifier or a preflight-only check.
- MCP Events subscriptions (`src/domain/mcp/`, README's "MCP Events
  subscriptions") match through the `mcp_event_subscription_event` index
  table; never match by scanning subscription rows. They offer only
  `MCP_EVENT_NAMES` (stable catalog events), each with its sentence in
  `src/domain/mcp/catalog.rs` (a test fails without one). `enable-mcp-events` gates
  subscribing and every delivery, plus `enable-mcp-events-chatgpt` under
  ChatGPT's profile (README's "Rollout"); a new MCP Events path
  asks `McpEventsRollout` too, and treats unreadable as off.
