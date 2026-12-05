# memory_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`memory`](../AGENTS.md).

## Map

- `config`: The memory tool's startup configuration, read from the environment.
- `generator`: The generic agent adapter accepts only a host-supplied read toolset.
- `jev_judge`: The privacy judge: one Jev call per piece of memory, asking one yes/no question per privacy rule.
- `pg_memory_repo`
