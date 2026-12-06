# slack_integration

Browser-staged Slack export imports: parse an export (`core/src/slack/`), map
it onto Macro channels, messages and users (`core/src/importer/targets.rs`),
and run the import as a job (`inbound/src/worker.rs`). Channel and message
storage belong to `channels` and `chat`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p slack_integration_core -p slack_integration_inbound -p slack_integration_outbound` (`SQLX_OFFLINE` unset).

## Gotchas

- Mentions are reconciled after import (`core/src/reference_reconciliation.rs`);
  never resolve them inline in `slack/references.rs`.
- Channel publications go through a coalesced outbox
  (`outbound/src/pg_slack_import_repo/channel_updates.rs`) written in the same
  transaction as the import's changes.
- `references::peek_next` gives only an unlocked identity: recheck it with `next_for_job_in` under the job fence before patching a message.
