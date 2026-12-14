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
  `find_owner` refuses a grant whose managed person's team turned
  account managers off.
- Both manager credentials resolve through one `find_owner` query (`pg_user_api_key_authorization.rs`): every
  grant condition (active, unexpired, used in 7 days, same team, team switch
  on, single-account rules) sits once in its outer `WHERE`, so it holds for both.
- `mark_harness_token_used` writes at most once a minute and skips a locked
  row; never make it a per-request `UPDATE`.
