# agent_session_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`agent_session`](../AGENTS.md).

## Map

- `postgres`: Postgres implementation of the agent session and agent session log repositories, the fold's log source, and th…
- `coding_agents_client`: Internal transport for coding agent discovery and dispatch.
- `name_generator`: Haiku-backed automatic session naming.
- `activity_summarizer`: Nemotron-backed live activity summaries.
- `connection_gateway_realtime`: Streaming a live session's log to a channel's viewers.
- `broker_lifecycle_publisher`: Publishing lifecycle facts to the event broker.
- `notifications`: Durable system notifications.
- `runtime_sessions`: Runtime session reconciliation lookups.
