# Event streams

Public event streams: every `event_stream_service` process (2 tasks, reached
through the gateway's `/dss/events/*` and `/dss/webhook/events/stream`) consumes the
public Kafka topics with its own ungrouped consumer, keeps the last 2
minutes in memory for streams that resume (a fresh process first fills them
from the 2 minutes before it started), and fans events out to its SSE
streams ([architecture](../architecture/event-streams.md)). Monitors:
`infra/stacks/monitoring/monitors/event-streams.ts`. None pages.

Live streams are best effort: replay is at most 2 minutes, less when the
feed fills up (see below). Webhooks are the durable delivery. Preview email
events are not live-streamed until the `public-event-stream-email` service
flag is on (default off); webhooks deliver them either way.

Every process reads all 27 public topics (main's stream read about 10) and
re-reads the last 2 minutes of them each time it starts, so Kafka read load
grows with the number of event stream service tasks; while the email flag is off the
consumer still fetches `macro.email` and drops it before decoding.

## Feed evicting early

`events.stream.feed_evicted_early` counts events the resume feed dropped for
capacity (4,096 per process) while younger than its 2-minute retention, and
`events.stream.feed_window` is how far back the feed reaches (the age of its
oldest event when one is kept). Either one means resuming clients replay
less than 2 minutes in that process. Usually a family's rate rose (or
`public-event-stream-email` was turned on): find it from the topics'
`aws.kafka.messages_in_per_sec`. Turn the email flag back off, or raise
`FEED_CAPACITY` in `crates/platform/events/event_stream/core/src/feed.rs` with the memory
estimate in the architecture doc's "Memory" section.

## Fan-out lag

`events.stream.fan_out_lag` is high in one process: look at its
`events.stream.fan_out` and `events.stream.resolve_access` spans and its
"live event stream consumer" logs. A slow access lookup holds every later
event, and so does the heartbeat: streams stop hearing heartbeats and clients
reconnect. One event's lookups, retries included, are cut off after 2 s
(`RESOLVE_TIMEOUT`), so a stuck query holds the consumer at most that long
per event. A transiently failing or timed-out lookup is retried (about 300
ms per event, inline) and then closes the streams it would reach as
`lagged`, and clients
resume: during an `entity_access` or database outage expect fan-out lag to
grow and a wave of reconnects that replay into the same failing lookups. A
permanently failing one (missing entity, bad data) admits nobody and logs at
error; no stream closes.

## No heartbeats

Clients reconnecting because they hear no `event: heartbeat`: the process's
consumer is not progressing by its librdkafka statistics (look for "live
event stream consumer stopped progressing" and "live event stream consumer
stopped" logs). A consumer that stops is restarted after a second, from
the offsets it had reached, so its streams get what was published meanwhile
late.

## Slow resume after a deploy

A fresh process fills its feed before resuming streams replay ("live event
stream consumer filled the feed", with `elapsed_ms`); they wait at most
10 s. "gave up waiting for the feed to fill" means a partition had not
reached its end offset in that time: streams replayed what was there, and
the rest of the fill is still kept, never delivered live.
