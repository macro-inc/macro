# cursor_cloud_agents_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`cursor_cloud_agents`](../AGENTS.md).

## Map

- `http_prompt_images`: Fetches pasted links that turn out to be images.
- `postgres_journal`: Fenced durable journal for hosted sessions.
- `static_file_artifacts`: Re-hosts artifacts on Macro's static file service.
- `api`: The Cursor cloud API client: reqwest + SSE, implementing the domain ports.
