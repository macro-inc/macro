# event_stream

## What it is

Part of event streams (public events through webhooks, SSE and the SDK). The
core both deliveries share: normalization from each event's declared
access, filters, the event catalog and OpenAPI union, and the live stream
(`GET /events/stream`, alias `GET /webhook/events/stream`, `GET
/events/catalog`) with cursors over a Redis log.

## How it works

`public-event-log` (grouped Kafka consumer, `inbound/log_writer.rs`) appends
each public event with its audience, plus access invalidations, to the Redis
Stream `events:v1` (1 h, MAXLEN ~1.5M). Every DSS process tails it from `$`
(`outbound/redis_log.rs`) and `domain/fan_out.rs` delivers each entry once:
filter index → resolve the audience once for all matching local streams
(`domain/access.rs`) → per-stream buffer. `domain/stream.rs` replays from a
cursor (SSE `id` = Redis entry id), or by mint time from a broker event id
when asked to `resume`, then goes live, and closes with a control event
(`lagged`, `revoked`, `reset`). The writer appends a heartbeat entry every
20 s while its Kafka consumer progresses (`kafka_util::progress`); fan-out
turns it into an `event: heartbeat` on every stream.

## Start here

- `src/domain/catalog.rs`: `public_event_registry!` — the one registration
  that makes a family public (catalog, wildcards, OpenAPI `WebhookEvent`).
  `catalog/test.rs` checks it against every producer's `access()` using
  `catalog/access_samples.json`.
- `src/domain/access.rs`: audience rules per class and the caches.
- `src/domain/stream.rs`: open, replay (cursor or `resume` by mint time),
  live, close; an agent teammate's `traceparent`.
- `src/inbound/stream_router.rs`: the SSE wire (`: open` comment, heartbeat
  header and event, `resume` and `Last-Event-ID`).
- `src/topics.rs`: public topics (`DeclaredMacroEvent`), the log's topics
  (`LogMacroEvent`) and `INTERNAL_TOPICS`.

## Scope

- Owns: normalization, filters, catalog/union, webhook lifecycle event types,
  the public event log, fan-out, SSE.
- Not here: webhook CRUD, matching and delivery → `crates/webhook`; the
  access contract and vocabulary → `crates/event_access`.

## Boundaries

- Depends on: `event_access`, `macro_event_broker`, the public producers'
  event crates, `entity_access` (ports), `rate_limit`, `feature_flags`.
- Used by: `crates/webhook`, `services/document_storage_service` (hosts the
  router, writer and fan-out).

## Recipes

- Make a family public: its producer's `access()` returns `Public` →
  add its block to `public_event_registry!` → move its topic from
  `INTERNAL_TOPICS` into both `declare_topics!` lists → add its arm in
  `crates/webhook/src/inbound/kafka_consumer.rs` (`ingest_public_event`) →
  enable the producer's schema feature in this crate's `schema` feature →
  add samples of every event type to
  `src/domain/catalog/access_samples.json` (or list an always-internal
  type in `ALWAYS_INTERNAL` in `catalog/test.rs`). New families ship
  `Preview` (flag `public-event-stream`) first.
- New access-changing event: return its `Invalidation` in
  `domain/invalidations.rs`; if its topic is internal, add it to
  `ACCESS_CHANGE_TOPICS` and `LogMacroEvent`.
- New audience class: `event_access::Audience` → `domain/access.rs` →
  webhook mapping in `crates/webhook/src/domain/ingestion.rs`.

## Checks

- `cargo nextest run --all-features -p event_stream` (Redis on
  `REDIS_URL`, default `redis://127.0.0.1:6379`, for `outbound::redis_log`).
- `cargo nextest run --all-features -p webhook` when filters, catalog or
  normalization change.

## Gotchas

- Sharing with a channel publishes no event, so every structural event of a
  shareable entity (document/project/chat create, update, copy, restore;
  database/form/initiative create, rename, restore, sharing, appearance)
  evicts it in `domain/invalidations.rs`. A share followed only by
  high-frequency events (interactions, saves, table writes) reaches new
  members within the 5 s cache.
- Access adapters must not cache: `entity_access`'s 10 s wrappers are
  bypassed (`get_users_by_entity_uncached`, `is_accessor`) so eviction on a
  logged revocation is exact.
- Link-share viewers are never in an audience; a bot listens as its acting
  user and sees `owner`/`recipient` events only if that user owns it. A
  harness runtime (the coding agent daemon) listens as the user it acts for.
- `Audience::Person` is live-stream only: the user's own streams in any scope
  (a team-shared runtime streams team-scoped). Webhooks ignore it; composer
  session requests use it next to `Owner` for the requester and the runtime's
  user.
- Metrics (`src/metrics.rs`, global OTel meter): `events.stream.open`,
  `events.stream.closes{reason}`, `events.stream.fan_out_lag`,
  `events.log.append_lag`, `events.stream.tail_gaps`. No ids as attributes.
- An audience resolution error drops that event for those streams; it never
  closes them. Upstream is at most once (no outbox); SSE is at least once
  within the replay window when the client resumes with its cursor.
- `channel.participant_removed` is `Entity` only (unchanged behaviour of a
  stable event): the removed user no longer has access, so neither streams nor
  webhooks deliver the removal to them. New removal events (such as
  `team.member_removed`) add a `Snapshot` of who was removed.
- A stream re-validates the headers it opened with every 60 s, so an expired
  session closes it as `revoked`; clients reconnect with a fresh credential.
- The writer's kill switch stops every live stream's events and heartbeats,
  flagged or not, agent triggers, DMs and agent mail included (the old
  per-process consumer is gone); webhooks are unaffected.
- Resuming (main's contract, which macrod, teammates and the SDK's
  `listen({ resume })` rely on): `resume=true` with a `Last-Event-ID` works
  on every stream. A UUIDv7 broker event id, or a floor macrod mints from a
  timestamp, replays events minted from 5 s before it on, except that
  event; clients drop repeats by id. A cursor (flagged streams) resumes
  after it. Either replays at most the last 2 minutes
  (`REQUESTED_REPLAY_WINDOW`, main's feed retention), so an agent holding an
  hours-old id never pages the whole log on reconnect; only a flagged
  `?cursor=` replays the retained hour (410 past it). Never refused: an
  unreadable id opens live, an older one replays the window. Such a stream closes as `lagged` when its
  buffer fills; a live-only unflagged stream skips instead.
- Heartbeats: every response carries `x-macro-stream-heartbeat: 20`; streams
  hear `event: heartbeat` (data `{}`, no id) after the entries before it, at
  most once per 10 s however many writers append them, and none while no
  writer progresses or this process cannot read the log. Every stream opens
  with an `: open` comment so the gateway forwards its headers at once.
- A stream whose user is an agent teammate (`TeamAgentDirectory`, a
  `team_agents` row, checked once per stream) gets a top-level `traceparent`
  in each event's `data`, from a `webhook.stream.deliver` span under the
  fan-out (or replay) span, only when the broker record carried its
  publisher's trace (`LogRecord::publisher_traced`, set by the writer from
  `kafka_util::record_trace_context`). Nobody else gets one; persisted
  webhooks never.
- `ContactsOf` admits a subscriber who has the user in their directory
  (directed; DSS reads it through the `contacts-list-reads` flag).
- Without the flag a stream behaves as before: no cursors (but `resume`
  above), SSE ids are event ids, `*` matches every stable event (main's contract; agents rely on it),
  `family.*` is a literal name, preview events are never delivered, and any
  `*` string passes validation as a literal. `filters::WildcardSupport` says
  which wildcards each delivery honours.

## Related

- Docs: `crates/webhook/README.md` · `docs/guides/add-kafka-event.md` ·
  Rules: `.agents/rules/observability.md`
