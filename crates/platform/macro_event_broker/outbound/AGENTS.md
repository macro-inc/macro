# macro_event_broker_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`macro_event_broker`](../AGENTS.md).

## Map

- `kafka_event_publisher`: Kafka adapter implementing the `EventPublisher` port.
- `spawner`: Tokio adapters implementing the `Spawner` port.
