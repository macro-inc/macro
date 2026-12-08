# Event streams

Public Macro events leave through two deliveries that share one core,
`crates/platform/events/event_stream`: persisted webhooks (`crates/integrations/webhook`) and live SSE
streams (`GET /events/stream`, alias `GET /webhook/events/stream`). Who
receives each event, and in what shape, is the event's own declaration
([access model](../../crates/platform/events/event_access/ACCESS_MODEL.md)); the webhook
contract (event names, filters, retries) is
[crates/integrations/webhook/README.md](../../crates/integrations/webhook/README.md). Short paths below
are relative to `crates/platform/events/event_stream`.

## How the live stream works

Each `event_stream_service` process runs its own ungrouped Kafka consumer over
the public topics (`inbound/src/stream_consumer.rs`). The gateway and the
local proxy route `/dss/events/*` and `/dss/webhook/events/stream` to that
service, so clients keep the storage service's paths. A
freshly started process seeks every partition to its first record of the
last 2 minutes (`KafkaEventConsumer::assign_topics_since`, by broker
timestamp) and fills the feed with what was published before it started,
delivering none of it live; resuming streams wait for the fill (at most
`FILL_WAIT`, 10 s). A restarted consumer resumes from the offsets the last
run reached (`StreamConsumerState`), so what was published meanwhile arrives
late rather than never. Each record is normalized from its declared access
(`core/src/invalidations.rs`, `core/src/normalize.rs`) and handed to
`core/src/fan_out.rs`, which applies its access invalidations, keeps its public
event in the in-memory feed (`core/src/feed.rs`: 2 minutes, at most 4,096
events), and delivers it once: filter index → resolve the audience once for
all matching local streams (`core/src/access.rs`) → per-stream buffer.
`core/src/stream.rs` replays from the feed by mint time when a client asks to
`resume`, then goes live, and closes with a control event (`lagged`,
`revoked`). SSE ids are broker event ids on every stream. The consumer hands
every stream an `event: heartbeat` every 20 s while it progresses
(`kafka_util::progress`). Nothing is shared between processes: replay is 2 minutes, and webhooks are
the durable delivery.

## Making a family public

- Its producer's `access()` returns `Public` →
  add its block to `public_event_registry!` → move its topic from
  `INTERNAL_TOPICS` into both `declare_topics!` lists → add its arm in
  `crates/integrations/webhook/inbound/src/kafka_consumer.rs` (`ingest_public_event`) →
  enable the producer's schema feature in `event_stream`'s `schema` feature →
  add samples of every event type to
  `core/src/catalog/access_samples.json` (or list an always-internal
  type in `ALWAYS_INTERNAL` in `core/src/catalog/test.rs`). New families ship
  `Preview` (flag `public-event-stream`) first.
- New access-changing event: return its `Invalidation` in
  `core/src/invalidations.rs`; if its topic is internal, add it to
  `ACCESS_CHANGE_TOPICS` and `StreamMacroEvent`.
- New audience class: `event_access::Audience` → `core/src/access.rs` →
  webhook mapping in `crates/integrations/webhook/core/src/ingestion.rs`.

## Behaviour and invariants

- Sharing with a channel publishes no event, so every structural event of a
  shareable entity (document/project/chat create, update, copy, restore;
  database/form/initiative create, rename, restore, sharing, appearance)
  evicts it in `core/src/invalidations.rs`. A share followed only by
  high-frequency events (interactions, saves, table writes) reaches new
  members within the 5 s cache.
- Access adapters must not cache: `entity_access`'s 10 s wrappers are
  bypassed (`get_users_by_entity_uncached`, `is_accessor`) so eviction on a
  consumed revocation is exact.
- Link-share viewers are never in an audience; a bot listens as its acting
  user and sees `owner`/`recipient` events only if that user owns it. A
  harness runtime (the coding agent daemon) listens as the user it acts for.
- `Audience::Person` is live-stream only: the user's own streams in any scope
  (a team-shared runtime streams team-scoped). Webhooks ignore it; composer
  session requests use it next to `Owner` for the requester and the runtime's
  user.
- Metrics (`core/src/metrics.rs`, global OTel meter): `events.stream.open`,
  `events.stream.closes{reason}`, `events.stream.fan_out_lag` (Kafka record
  timestamp to fan-out), `events.stream.feed_evicted_early` and
  `events.stream.feed_window` (see Memory). No ids as attributes.
- The email family (about 50 events a second, preview-only) is skipped by
  every process' consumer before decoding until the default-off service flag
  `public-event-stream-email` is on (`core/src/switches.rs`, refreshed every
  minute in the background): until then preview email events are not
  live-streamed. Webhooks deliver them either way.
- Audience lookup errors are classified as webhook ingestion does
  (`outbound/src/entity_access.rs`). Only a transient one (`AccessError::Unavailable`)
  is retried twice (50 ms, 250 ms), all within 2 s (`RESOLVE_TIMEOUT` in
  `core/src/fan_out.rs`; a lookup still running then counts as transient, so a
  stuck query never holds the consumer longer); if it still fails, every stream the event
  may reach (and a replaying stream) closes as `lagged` instead of skipping
  it, so resuming clients replay it. A missing entity (`NotFound`, such as a
  deleted call) admits nobody, and a permanent error (`Internal`,
  `Unauthorized`) is logged at error and admits nobody: the event is dropped
  and no stream closes, so a resume never loops on it.
  Upstream is at most once (no outbox); SSE is at least once within the
  2-minute feed when the client resumes with its last event id (every
  process keeps every public event, so whichever it reaches holds it); a
  process started by a deploy fills the 2 minutes before it first, and a
  restarted consumer resumes from its offsets. Longer gaps are missed:
  webhooks are the durable path.
- `channel.participant_removed` is `Entity` only (unchanged behaviour of a
  stable event): the removed user no longer has access, so neither streams nor
  webhooks deliver the removal to them. New removal events (such as
  `team.member_removed`) add a `Snapshot` of who was removed.
- A stream re-validates the headers it opened with every 60 s, so an expired
  session closes it as `revoked`; clients reconnect with a fresh credential.
- Resuming (main's contract, which macrod, teammates and the SDK rely on):
  `resume=true` with a `Last-Event-ID` works the same on every stream,
  flagged or not. A UUIDv7 broker event id, or one macrod mints from a
  timestamp, replays the feed's events minted or published (broker record
  timestamp) from 5 s before it on, except that event; clients drop repeats
  by id. Publish time catches an event an outbox published long after it
  minted its id. The SDK reconnects before its first event with an id minted
  when the stream opened. At most the last 2 minutes
  (`FEED_RETENTION`, 4,096 events) are kept. Never refused: an unreadable id
  opens live, an older one replays what is kept. Without `resume=true` a
  `Last-Event-ID` is ignored, so a browser `EventSource` never replays. A
  resuming stream closes as `lagged` (naming its last delivered event id)
  when its buffer fills; a live-only unflagged stream skips instead.
- Heartbeats: every response carries `x-macro-stream-heartbeat: 20`; streams
  hear `event: heartbeat` (data `{}`, no id) after the events before it, and
  none while this process' consumer is not progressing. Every stream opens
  with an `: open` comment so the gateway forwards its headers at once.
- A stream whose user is an agent teammate (`TeamAgentDirectory`, a
  `team_agents` row, checked once per stream) gets a top-level `traceparent`
  in each event's `data`, from a `webhook.stream.deliver` span under the
  fan-out (or replay) span, only when the broker record carried its
  publisher's trace (`kafka_util::record_trace_context`). Nobody else gets
  one; persisted webhooks never.
- `ContactsOf` admits a subscriber who has the user in their directory
  (directed; the stream reads it through the `contacts-list-reads` flag).
- Without the flag a stream behaves as before: `*` matches every stable
  event (main's contract; agents rely on it), `family.*` is a literal name,
  preview events are never delivered, and any `*` string passes validation
  as a literal. `filters::WildcardSupport` says
  which wildcards each delivery honours.

## Memory

The feed holds at most 4,096 events per process (`FEED_CAPACITY`; about
1-2 KB each, so under 10 MB) for at most 2 minutes (`FEED_RETENTION`). It
holds the full 2 minutes only while public events stay under about 34 a
second (4,096 / 120 s):

- Email off (`public-event-stream-email`, the default): the measured prod
  topics (7 days, 2026-11) give about 12k events an hour at the median
  (about 3.3 a second) and 60k in the peak hour (about 17 a second; documents
  10.6, properties 4.2, GitHub 1.1, messages 0.4, the rest under 0.2). That
  fits about 4 minutes at the peak-hour average. Calendar and activity have
  only lower bounds (at least 0.8 and 0.5 a second), and notifications and
  mentions are unmeasured; bursts inside the peak hour run higher.
- Email on: `macro.email` adds about 52 a second at the median and 147 in
  the peak hour, so the feed holds about 80 s at the median and under 30 s at
  peak. That is why the email family stays off the live stream until the
  feed is sized for it.

`events.stream.feed_evicted_early` and `events.stream.feed_window` show
when the window shrinks below 2 minutes ([runbook](../runbooks/event-streams.md#feed-evicting-early)).
A longer per-team replay is future design, and webhooks are the durable
path.
