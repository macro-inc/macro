# macro_authorization_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`macro_authorization`](../AGENTS.md).

## Map

- `macro_auth`: JWT validation backed by the shared `macro_auth` implementation.
- `noop`: JWT validation adapter for internal-only services.
- `pg_bot_authorization`: PostgreSQL facts for bot authorization.
- `pg_harness_authorization`: PostgreSQL facts for harness authorization.
- `pg_user_api_key_authorization`: PostgreSQL facts for user API key authorization.

## Gotchas

- `mark_account_manager_grant_used` records the grant's `firstUsed` event in
  the same statement, only for the request that finds `last_used_at` unset;
  `find_key_owner` refuses a grant whose managed person's team turned
  account managers off.
