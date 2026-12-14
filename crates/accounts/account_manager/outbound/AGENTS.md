# account_manager_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`account_manager`](../AGENTS.md).

## Map

- `dm_delivery`: Posts account manager requests and approvals into the pair's DM.
- `pg_account_manager_repo`: PostgreSQL repository for `account_manager_grants`.

## Gotchas

- Every status change also appends to `account_manager_grant_events` in the
  same transaction (`record_events`): a new change records its kind there too.
  A change no one made (expiry, the pair parting) records no actor (`system`).
- `account_manager_grant_events` and `account_manager_requests` have no
  foreign keys and store `"User".macro_user_id`, never the Macro user id (an
  email), so history outlives both accounts.
- DSS's `account_manager_notices` loop tells the person each `approved`,
  `claimed` and `firstUsed` event once (sets `notified_at`), under the pair's DM.
- Setting changes append to `account_manager_setting_events` (same rules: no
  foreign keys, `macro_user_id`s). The triggers raise `check_violation` named
  by `CONSTRAINT`; `broken_rule` maps those names, so keep them in step.
