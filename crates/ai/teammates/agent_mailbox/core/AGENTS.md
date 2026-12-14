# agent_mailbox_core

The domain: models, ports and services. No I/O. Family guide: [`agent_mailbox`](../AGENTS.md).

## Map

- `admin`: Operator views of the provider account's mailboxes, for `teammates_admin mail`.
- `arrivals`: Mail arriving in an agent teammate's mailbox: a provider delivery says which message arrived; the service read…
- `models`: Domain models for agent mailboxes.
- `ports`: Ports the agent mailbox service needs.
- `service`: The agent mailbox use cases: an agent teammate reads, sends and replies from its own mailbox, made the first t…
- `trace_context`: W3C trace context carried through the arrivals outbox, so the relay and the agent's handling stay in the trace…
- `wire`: Request and response bodies of the agent mailbox routes.

## Boundaries

- Keep provider-only `MailMessage` fields out of both serialization and the OpenAPI schema.

## Checks

- `just rust-check -p agent_mailbox_core --no-default-features`
