# agent_code_mode_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`agent_code_mode`](../AGENTS.md).

## Map

- `postgres`: Durable execution records scoped by session; deleting the session cascades.
- `reviews`: Session-scoped review persistence with optimistic revision checks.
- `turns`: Shared turn facts from the owning session domain.
