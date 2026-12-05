# Event streams

Public event streams: every `document_storage_service` process consumes the
public Kafka topics with its own ungrouped consumer from `Latest`, keeps the
last 2 minutes in memory for streams that resume, and fans events out to its
SSE streams ([architecture](../architecture/event-streams.md)). Monitors:
`infra/stacks/monitoring/monitors/event-streams.ts`. None pages.

Live streams are best effort: events published while a process was not
consuming (a deploy, a consumer restart) are missed there, and replay is at
most 2 minutes. Webhooks are the durable delivery.

## Fan-out lag

`events.stream.fan_out_lag` is high in one process: look at its
`events.stream.fan_out` and `events.stream.resolve_access` spans and its
"live event stream consumer" logs. A slow access lookup holds every later
event, and so does the heartbeat: streams stop hearing heartbeats and clients
reconnect. A transiently failing lookup is retried (about 300 ms per event,
inline) and then closes the streams it would reach as `lagged`, and clients
resume: during an `entity_access` or database outage expect fan-out lag to
grow and a wave of reconnects that replay into the same failing lookups. A
permanently failing one (missing entity, bad data) admits nobody and logs at
error; no stream closes.

## No heartbeats

Clients reconnecting because they hear no `event: heartbeat`: the process's
consumer is not progressing by its librdkafka statistics (look for "live
event stream consumer stopped progressing" and "live event stream consumer
stopped" logs). A consumer that stops is restarted after a second, from
`Latest`.
