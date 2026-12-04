# password_events

## What it is

Kafka event models for two topics:

- `macro.passwords`: committed vault facts addressed to one account, such as
  the resolution of an agent's access request.
- `macro.password_vault` (`src/vault.rs`): id-only hints that a team vault's
  metadata changed (items, folders, agent access), keyed by vault id (a team
  vault's id is its team id), for live metadata readers.

## Scope

- Owns: `PasswordTopicEvent` and its metadata, keyed by the addressed user;
  `PasswordVaultTopicEvent`, keyed by vault.
- Not here: the outbox and publishing (document_storage_service, from the
  `passwords` outbox), webhook and SSE delivery → `crates/integrations/webhook`.

## Boundaries

- Depends on: `macro_event_broker_core`, `macro_event_topics`, `macro_user_id`.
- Used by: `document_storage_service`, `webhook`.

## Checks

- `cargo test -p password_events --all-features`

## Gotchas

- `event_type` names are public webhook event names; renaming one breaks
  SDK and webhook consumers.
- Events are refresh hints, never grants or secret material. The routing
  `recipient_user_id` is stripped before webhook delivery.
- Vault hints carry ids only (no names, URLs or grants): a reader re-reads them
  through the passwords service as itself. They are published best effort after
  commit, so readers re-read the vault when they (re)subscribe.
