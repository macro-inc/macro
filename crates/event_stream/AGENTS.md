# event_stream

The core both public-event deliveries share: normalization from each event's
declared access, filters, the catalog and OpenAPI union, webhook lifecycle
types, and the live stream (`GET /events/stream`, alias
`/webhook/events/stream`, `/events/catalog`) over the Redis log `events:v1`.
How it works and every stream invariant: `docs/architecture/event-streams.md`.
Access: `crates/event_access/ACCESS_MODEL.md`. CRUD/delivery: `crates/webhook`.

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

- `cargo nextest run --all-features -p event_stream` (Redis on `REDIS_URL`)
  and `-p webhook` when filters, catalog or normalization change.

## Gotchas

- The unflagged stream is a contract macrod, teammates and the SDK rely on:
  `resume=true` + `Last-Event-ID` (broker id) replays the last 2 minutes and is
  never refused, `x-macro-stream-heartbeat` + `event: heartbeat`, an `: open`
  comment, lag-close for resuming streams, `traceparent` for agent teammates.
  Change none of it without the client side.
- Access adapters must not cache (bypass `entity_access`'s 10 s caches); the
  stream's own 5 s caches are evicted by logged invalidations.
- Sharing with a channel publishes no event: structural events of shareable
  entities evict them in `invalidations.rs`.
- The writer's kill switch stops every live stream (agent triggers, DMs, mail
  included); webhooks are unaffected.
- Link-share viewers are never in an audience; a bot listens as its acting
  user. A transient lookup failure is retried, then closes the streams it may
  reach as `lagged`; a missing entity or permanent error admits nobody.
