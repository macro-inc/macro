# soup_realtime_inbound

The Kafka consumer that maps document/project/chat/email/channel/property/call/pull-request and agent session lifecycle events to `Patch::Updated`/`Patch::Deleted` and drives `soup_realtime_core`'s service. It depends on every source domain's event types, which is why it is its own crate: a mapping edit rebuilds only this crate and DSS. Family guide: [`soup_realtime`](../AGENTS.md).

## Map

- `kafka_consumer`: Kafka consumer for events that change Soup items.
- `soup_consumer`: Independent Kafka consumer for recipient-targeted Soup messages.

Details: [README.md](README.md).
