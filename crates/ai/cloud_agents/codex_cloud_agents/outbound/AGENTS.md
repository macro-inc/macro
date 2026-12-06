# codex_cloud_agents_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`codex_cloud_agents`](../AGENTS.md).

## Map

- `openai`: Direct HTTP implementation of the device flow observed in Codex and OpenCode.
- `postgres_journal`: Durable cloud conversations bound to the host session's management claim.
