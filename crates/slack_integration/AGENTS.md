# slack_integration

Role model for `pattern-background-jobs`; keep it exemplary, change the skill when you change the shape.

Browser-staged Slack export imports: parse an export (`src/domain/slack/`), map
it onto Macro channels, messages and users (`src/domain/importer/targets.rs`),
and run the import as a job (`src/inbound/worker.rs`). Channel and message
storage belong to `channels` and `chat`.

## Checks

- `cargo test -p slack_integration` (`SQLX_OFFLINE` unset).

## Gotchas

- Mentions are reconciled after import (`src/domain/reference_reconciliation.rs`);
  never resolve them inline in `slack/references.rs`.
- Channel publications go through a coalesced outbox
  (`src/outbound/pg_slack_import_repo/channel_updates.rs`) written in the same
  transaction as the import's changes.
