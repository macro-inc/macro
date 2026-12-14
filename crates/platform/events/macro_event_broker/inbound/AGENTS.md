# macro_event_broker_inbound

Kafka consumers for typed Macro events, built on the core's event-consumer port. Family guide: [`macro_event_broker`](../AGENTS.md).

## Map

- `kafka_event_consumer`: Kafka adapter implementing the event consumer port.
- `message`: Kafka record ownership at the domain port boundary.

## Start here

- `src/kafka_event_consumer.rs` wraps the Kafka consumer for typed topic subscriptions.
- `src/message.rs` exposes the original record through the core's message-parts port.

## Gotchas

- Use `new` for grouped subscriptions and `new_ungrouped` for manual assignment
  of the declared topics. The listener chooses its starting offsets and commit policy.

## Checks

- `just rust-test -p macro_event_broker_inbound`
