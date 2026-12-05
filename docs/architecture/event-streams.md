# Event streams

Public Macro events leave through two deliveries that share one core,
`crates/event_stream`: persisted webhooks (`crates/webhook`) and live SSE
streams (`GET /events/stream`, alias `GET /webhook/events/stream`). Who
receives each event, and in what shape, is the event's own declaration
([access model](../../crates/event_access/ACCESS_MODEL.md)); the webhook
contract (event names, filters, retries) is
[crates/webhook/README.md](../../crates/webhook/README.md). Short paths below
are relative to `crates/event_stream/src`.

## How the live stream works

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

## Making a family public

- Its producer's `access()` returns `Public` →
  add its block to `public_event_registry!` → move its topic from
  `INTERNAL_TOPICS` into both `declare_topics!` lists → add its arm in
  `crates/webhook/src/inbound/kafka_consumer.rs` (`ingest_public_event`) →
  enable the producer's schema feature in `event_stream`'s `schema` feature →
  add samples of every event type to
  `domain/catalog/access_samples.json` (or list an always-internal
  type in `ALWAYS_INTERNAL` in `catalog/test.rs`). New families ship
  `Preview` (flag `public-event-stream`) first.
- New access-changing event: return its `Invalidation` in
  `domain/invalidations.rs`; if its topic is internal, add it to
  `ACCESS_CHANGE_TOPICS` and `LogMacroEvent`.
- New audience class: `event_access::Audience` → `domain/access.rs` →
  webhook mapping in `crates/webhook/src/domain/ingestion.rs`.

## Behaviour and invariants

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
- Audience lookup errors are classified as webhook ingestion does
  (`outbound/entity_access.rs`). Only a transient one (`AccessError::Unavailable`)
  is retried twice (50 ms, 250 ms); if it still fails, every stream the event
  may reach (and a replaying stream) closes as `lagged` instead of skipping
  it, so resuming clients replay it. A missing entity (`NotFound`, such as a
  deleted call) admits nobody, and a permanent error (`Internal`,
  `Unauthorized`) is logged at error and admits nobody: the event is dropped
  and no stream closes, so a resume never loops on it.
  Upstream is at most once (no outbox); SSE is at least once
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
