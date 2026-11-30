# integration_realtime

## What it is

Connectors (Macro Connect): delivers how a user's connects of apps and servers
finish to that user's open web apps, behind the `integrationConnectResults`
GraphQL subscription.

## How it works

`IntegrationTopicConsumer` reads `macro.integrations` ungrouped at
`InitialOffset::Latest` (every process sees every new record, nothing is
committed) and hands each `ConnectFinishedMetadata` to `ConnectResultFanOut`,
which publishes it to a per-user broadcast channel. `subscribe(user)` returns
a stream of that user's results; it ends with `ConnectResultsMissed` when the
subscriber was too slow or fell behind.

## Start here

- `src/domain/service.rs`: the fan-out and subscription stream.
- `src/outbound/kafka_consumer.rs`: the Kafka adapter and its decoding.

## Scope

- Owns: the consumer, the per-user fan-out, the `ConnectResultSubscriptions` port.
- Not here: the event shape → `crates/integration_events`; the GraphQL field →
  `crates/complete_graph` (`integration.rs`); spawning →
  `services/document_storage_service` (`server.rs`).

## Boundaries

- Depends on: `integration_events`, `broadcast`, `kafka_util` (feature `consumer`).
- Used by: `complete_graph` (port only, `default-features = false`),
  `document_storage_service`.

## Checks

- `cargo test -p integration_realtime`

## Gotchas

- Results are hints. A missed one is not redelivered: the client reads the
  connection itself and resubscribes after an error.
- A record that does not decode is logged and skipped; it never stops the
  consumer.

## Related

- Docs: `docs/guides/add-kafka-event.md` (section 6)
