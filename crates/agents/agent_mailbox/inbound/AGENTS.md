# agent_mailbox_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`agent_mailbox`](../AGENTS.md).

## Map

- `axum_router`: HTTP routes for agent mailboxes.
- `webhook`: The mail provider's `message.received` webhook, mounted at `WEBHOOK_PATH`: verified against the signing secr…
