# slack_integration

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
- `references::peek_next` gives only an unlocked identity: recheck it with `next_for_job_in` under the job fence before patching a message.
