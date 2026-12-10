# agent_mailbox_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`agent_mailbox`](../AGENTS.md).

## Map

- `axum_router`: the agent's own HTTP routes and the mail snapshot routes.
- `rpc`: the agent mailbox and `mail` admin halves of `email_service_rpc`, over the core.
- `webhook`: The mail provider's `message.received` webhook, mounted at `WEBHOOK_PATH`: verified against the signing secr…
