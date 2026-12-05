# event_stream

The core both public-event deliveries share: normalization from each event's
declared access, filters, the catalog and OpenAPI union, webhook lifecycle
types, and the live stream (`GET /events/stream`, alias
`/webhook/events/stream`, `/events/catalog`), fed by each process' own
ungrouped Kafka consumer. How it works and every stream invariant:
`docs/architecture/event-streams.md`. Access:
`crates/event_access/ACCESS_MODEL.md`. CRUD/delivery: `crates/webhook`.

## Make a family public

The producer's `access()` returns `Public` → its block in
`public_event_registry!` (`src/domain/catalog.rs`) → move its topic from
`INTERNAL_TOPICS` into both `declare_topics!` (`src/topics.rs`) → its
`ingest_public_event` arm in `crates/webhook/src/inbound/kafka_consumer.rs` →
the producer's schema feature in this crate's `schema` → samples in
`src/domain/catalog/access_samples.json` (or `ALWAYS_INTERNAL`). New families
ship `Preview`. Access-changing events return an `Invalidation`
(`src/domain/invalidations.rs`).

## Checks

- `cargo nextest run --all-features -p event_stream`, and `-p webhook` when
  filters, catalog or normalization change.

## Gotchas

- The stream is a contract macrod, teammates and the SDK rely on: SSE ids are
  broker event ids; `resume=true` + `Last-Event-ID` replays the process' last
  2 minutes (`src/domain/feed.rs`; a fresh process fills them from before
  it started, delivering none live) and is never refused;
  `x-macro-stream-heartbeat` + `event: heartbeat`, an `: open` comment,
  lag-close for resuming streams, `traceparent` for agent teammates. Change
  none of it without the client side. Webhooks are the durable path.
- The email family streams live only once the default-off service flag
  `public-event-stream-email` is on (`src/domain/switches.rs`); the feed's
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
