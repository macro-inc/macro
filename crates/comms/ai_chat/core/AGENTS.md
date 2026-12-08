# ai_chat_core

The domain: models, ports and services. No I/O. Family guide: [`ai_chat`](../AGENTS.md).

## Map

- `activity`: Event-to-activity mappings for this domain.
- `events`: Kafka event models for the `macro.chats` topic.
- `models`: Types used by the chat domain ports.
- `ports`: Port traits defining the chat domain boundaries.
- `service`: Default service implementation.
