# agent_mailbox_core

## What it is

Part of `agent_mailbox` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the other layers of the family and callers that need its models or ports.
- Keep provider-only `MailMessage` fields out of both serialization and the OpenAPI schema.

## Checks

- `cargo check -p agent_mailbox_core --no-default-features`
- `cargo check -p agent_mailbox_core --all-features --tests`
