# passwords_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`passwords`](../AGENTS.md).

## Map

- `availability`: Per-user rollout for human admission, independent of vault maintenance.
- `openbao`: Namespace-scoped OpenBao adapter.
- `postgres`: Metadata-only PostgreSQL adapter.
- `vault_setup`: Vault setup adapters.
