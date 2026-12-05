# whatsapp_linked_core

The domain: models, ports and services. No I/O. Family guide: [`whatsapp_linked`](../AGENTS.md).

## Map

- `events`: Session-service event and command types.
- `jid`: WhatsApp JIDs.
- `models`: Account, pairing, roster and chat list models shared with the web app.
- `people`: What a chat's people are called.
- `pictures`: DSS use case: staged profile pictures become static files.
- `ports`: Port traits.
- `provider`: WhatsApp as an external chat provider.
- `service`: DSS use cases: the account, pairing and chat list.
- `session`: In-process API for the session service.
- `signals`: `NOTIFY` channels between DSS and the session service.
