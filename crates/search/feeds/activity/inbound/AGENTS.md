# activity_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`activity`](../AGENTS.md).

## Map

- `activity_topic_consumer`: Independent Kafka consumer for activity topic events.
- `axum_router`: HTTP adapter: `GET /activity`, the acting user's own activity in a time range.
- `kafka_consumer`: Generic Kafka consumer that materializes activities from domain events.

## Boundaries

HTTP and Kafka adapters forward verified identities and materialized envelopes
to core services. The independent activity-topic listener uses both the
`consumer` and `realtime` features. Preserve agent correlation and verb context before ingest.

## Checks

- `just rust-test -p activity_inbound --all-features`.
