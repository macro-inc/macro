# Event streams

Public event streams: the `public-event-log` writer (in
`document_storage_service`) appends public events to the Redis stream
`events:v1`; every process tails it and fans out to SSE streams
([architecture](../architecture/event-streams.md)). Monitors:
`infra/stacks/monitoring/monitors/event-streams.ts`. None pages.

The kill switch is the PostHog flag `public-event-log-kill-switch`: it stops
every live stream, agent triggers, DMs and agent mail included; webhooks keep
working. Prefer fixing the cause.

## Writer lag

`events.log.append_lag` is high: the writer group is behind. Check the
`public-event-log` group's Kafka lag (queue alerts dashboard) and the writer's
`events.log.append` spans for slow or failing Redis appends. A large email
backlog: turn off `public-event-log-email` so the other topics catch up.

## Fan-out lag

`events.stream.fan_out_lag` is high in one process: look at its
`events.stream.fan_out` and `events.stream.resolve_access` spans. A slow
access lookup holds every later event. A transiently failing one is retried
(about 300 ms per event, inline) and then closes the streams it would reach
as `lagged`, and clients resume: during an `entity_access` or database outage
expect fan-out lag to grow and a wave of reconnects that replay into the same
failing lookups. A permanently failing one (missing entity, bad data) admits
nobody and logs at error; no stream closes.

## Tail gaps

`events.stream.tail_gaps` counted: a process's tail fell behind the log's
trim and reset every stream. Check Redis memory and evictions (Redis alerts
dashboard) and whether volume exceeds `MAX_LEN` (1.5M entries) within the
hour of retention.
