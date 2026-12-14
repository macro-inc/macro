# event_stream

The core both public-event deliveries share: normalization from each event's
declared access, filters, the catalog and OpenAPI union, webhook lifecycle
types, and the live stream (`GET /events/stream`, alias
`/webhook/events/stream`, `/events/catalog`), fed by each process' own
ungrouped Kafka consumer. How it works and every stream invariant:
`docs/architecture/event-streams.md`. Access:
`crates/platform/events/event_access/ACCESS_MODEL.md`. CRUD/delivery: `crates/integrations/webhook`.
Layers: core (ports, domain), inbound (SSE router, Kafka consumer), outbound.

## Make a family public

The producer's `access()` returns `Public` → its block in
`public_event_registry!` (`core/src/catalog.rs`) → move its topic from
`INTERNAL_TOPICS` into both `declare_topics!` (`core/src/topics.rs`) → its
`ingest_public_event` arm in `crates/integrations/webhook/inbound/src/kafka_consumer.rs` →
the producer core's `schema` feature, if it has one, on `event_stream_core`'s
dependency → samples in
`core/src/catalog/access_samples.json` (or `ALWAYS_INTERNAL`). New families
ship `Preview`. Access-changing events return an `Invalidation`
(`core/src/invalidations.rs`).

## Checks

- `just rust-nextest --all-features -p 'event_stream_*'`, and `-p 'webhook_*'` when
  filters, catalog or normalization change.

## Gotchas

- The stream is a contract macrod, teammates and the SDK rely on: SSE ids are
  broker event ids; `resume=true` + `Last-Event-ID` replays the process' last
  2 minutes (`core/src/feed.rs`; a fresh process fills them from before
  it started, delivering none live) and is never refused;
  `x-macro-stream-heartbeat` + `event: heartbeat`, an `: open` comment,
  lag-close when a stream falls behind, `traceparent` for agent teammates. Change
  none of it without the client side. Webhooks are the durable path.
- The email family streams live only once the default-off service flag
  `public-event-stream-email` is on (`core/src/switches.rs`); the feed's
  4,096 events hold 2 minutes only without it.
- Access adapters must not cache (bypass `entity_access`'s 10 s caches); the
  stream's own 5 s caches are evicted by consumed invalidations.
- Sharing with a channel publishes no event: structural events of shareable
  entities evict them in `invalidations.rs`.
- Link-share viewers are never in an audience; a bot listens as its acting
  user. A transient lookup failure is retried, then closes the streams it may
  reach as `lagged`; a missing entity or permanent error admits nobody.
- Internal credentials are refused except on `POST /events/stream`, which
  streams as the user `x-internal-macro-user-id` names (never a default
  identity) for the MCP server's MCP Events stream mode.
