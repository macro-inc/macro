# password_realtime

## What it is

Part of Passwords: keeps the web vault live. It consumes `macro.password_vault`
hints (ids only) and fans them out to this process's GraphQL subscribers,
keyed by vault. No composition root; starts no tasks itself.

## Start here

- `core/src/lib.rs`: `PasswordVaultRealtime` (`run` distributes, `subscribe`
  per vault through the object-safe `VaultHints`) and the `VaultHintConsumer`
  port.
- `inbound/src/lib.rs`: `VaultTopicConsumer`, ungrouped, from
  the end of every partition, committing nothing.

## Scope

- Owns: local fan-out of vault hints.
- Not here: what a hint means for a subscriber → `crates/graphql/graphql_passwords`
  (`passwordVaultUpdates` re-reads each id through the `passwords` service);
  publishing → `crates/accounts/passwords` (`VaultChangeSink`) and DSS's
  `outbound/passwords_vault_changes.rs`; the event types → `crates/accounts/password_events`.

## Boundaries

- Depends on: `broadcast`, `password_events`; the inbound layer adds
  `kafka_util`, `macro_event_broker`, `rdkafka`.
- Used by: `document_storage_service` (consumer task, `password_realtime_inbound`),
  `graphql_passwords` (`VaultHints`, `password_realtime_core` only).

## Checks

- `cargo test -p password_realtime_core -p password_realtime_inbound`

## Gotchas

- Hints grant nothing and carry no names; never widen them. A subscriber that
  falls behind is closed and must re-read the vault, as after any resubscribe.
- `run` returns after five failed receives in a row; DSS restarts it with
  backoff (5 s doubling to 5 min). A consumer starts at the end of the topic,
  so `run` closes every open subscription when it starts and when it stops:
  readers resubscribe and re-read instead of waiting on hints nobody heard.
- Rollout: `macro.password_vault` must exist before a DSS that consumes it
  deploys. A missing topic never fails startup; it only turns live updates off
  until the topic appears.
