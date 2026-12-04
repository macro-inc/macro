# kafka_util

Environment-aware Kafka transports (plaintext locally, MSK IAM hosted) with
trace propagation and typed grouped/ungrouped consumers. Transport mechanics
only: no domain decoding or retry policy. `Ungrouped` always uses manual
assignment with automatic commits and stores off.

## Checks

- The in-process librdkafka mock broker tests cover statistics, uncommitted
  application offsets, marks and the bounded prefetch; no Kafka or Docker
  needed. The mock refuses commits during a rebalance: prove revocation
  commits against a real broker.

## Gotchas

- Grouped consumers mark records handled (`mark_handled`); the client commits
  marks every second, on revocation, on drop and at a partition's first mark.
  Never commit per record (it queued requests behind a backlog until a
  consumer ran out of memory), except with `commit_handled` when a replay
  starts work that can't be deduplicated (agent commands and triggers). One
  that finishes out of order marks a partition's next offset (`mark_position`).
  Read [README](README.md#marks) (drop, order, `take_revoked`) before writing one.
- Statistics observers must keep MSK IAM token refresh working, never block,
  and never log raw statistics. Callbacks run while polling, so health
  reporters must detect stale samples instead of repeating an old zero lag.
- `src/progress.rs` `assess` decides whether a consumer is progressing; the
  webhook stream's heartbeat and the notification consumer's health read it.
- A grouped consumer reads all its partitions from one local queue, whose
  librdkafka limits apply as a whole: by default a backlogged partition puts up
  to 100,000 records ahead of every other. `GroupName::PREFETCH` bounds it per
  group (500 by default); a bounded queue drains about one fetch per partition per
  `BOUNDED_FETCH_QUEUE_BACKOFF_MS`, and an oversized batch is fetched whole.
- Consumer-group lag cannot describe an ungrouped consumer; use application
  positions and handle unknown offsets and prefetched records explicitly.
- `position` and `cached_watermarks` read the client's own state, which the
  fetcher keeps current while the application isn't receiving, so they work
  where statistics go stale. A high watermark stops once the prefetch queue
  is full.
- `assign_topics_since` looks offsets up by time; librdkafka's mock broker
  answers every time lookup with the end, so test the catch-up math
  (`catch_up`) directly and the lookup against a real broker.
- `KafkaEventProducer::send` records the event type on the `kafka.publish`
  span as `macro.event.type`.
- With `auto.offset.reset` set, librdkafka silently resets a partition after an
  error (out of range, truncated log, failing offset query), logging only an
  `OFFSET` warning. Consumers count those in `kafka.consumer.offset_resets`
  (`topic`), which the search freshness monitors read. rust-rdkafka takes its
  log level from the `log` crate (off in tests): keep consumer configs at
  warning or above, or the reset is hidden.
