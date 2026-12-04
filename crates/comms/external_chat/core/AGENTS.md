# external_chat_core

The domain: models, ports and services. No I/O. Family guide: [`external_chat`](../AGENTS.md).

## Map

- `models`: Added chats, messages, sends and attachments shared with the web app.
- `rich`: Polls, locations, contact cards, events and system lines.
- `effects`: Native notification outbox.
- `media`: Attachment import into static files.
- `ports`: Port traits, including the provider port.
- `service`: DSS use cases.
- `shape`: Pixel size and length of files sent from Macro.
- `timeline`: Timeline, read state and sharing contracts.
