# kafka_util

Environment-aware Kafka transports (plaintext locally, MSK IAM hosted) with
trace propagation and typed grouped/ungrouped consumers. Transport mechanics
only: no domain decoding or retry policy. `Ungrouped` always uses manual
assignment with automatic commits and stores off.

## Checks

- The in-process librdkafka mock broker tests cover statistics, uncommitted
  application offsets and the bounded prefetch; no Kafka or Docker needed.

## Gotchas

- An ungrouped consumer assigned at `InitialOffset::Latest` settles on its start in the background and can skip a record published right after; `assign_topics_from_now` reads the ends before it returns.
- Statistics observers must keep MSK IAM token refresh working, never block,
  and never log raw statistics. Callbacks run while polling, so health
  reporters must detect stale samples instead of repeating an old zero lag.
- `from_env_with_statistics` samples every 10 s for grouped and ungrouped
  consumers; a caught-up assignment can keep an invalid application position
  until its first delivery, while its cached watermark changes.
- `src/progress.rs` `assess` decides whether a consumer is progressing; the
  webhook stream's heartbeat and the notification consumer's health read it.
- A grouped consumer reads all its partitions from one local queue, whose
  librdkafka limits apply as a whole: by default a backlogged partition puts up
  to 100,000 records ahead of every other. `GroupName::PREFETCH` bounds it per
  group; a bounded queue drains about one fetch per partition per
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
