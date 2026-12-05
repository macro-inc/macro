# macro_authorization_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`macro_authorization`](../AGENTS.md).

## Map

- `macro_auth`: JWT validation backed by the shared `macro_auth` implementation.
- `noop`: JWT validation adapter for internal-only services.
- `pg_bot_authorization`: PostgreSQL facts for bot authorization.
- `pg_harness_authorization`: PostgreSQL facts for harness authorization.
- `pg_user_api_key_authorization`: PostgreSQL facts for user API key authorization.
