# universal_input_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`universal_input`](../AGENTS.md).

## Map

- `clairic`: Cloudflare Workers AI typed extraction.
- `temporal`: Nemotron extracts source facts; calendar arithmetic remains in the domain.
- `thread_due_date`: Nemotron reads a thread's deadline and event facts; the domain resolves their dates.
