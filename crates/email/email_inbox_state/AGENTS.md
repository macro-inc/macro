# email_inbox_state

Per-inbox state kept beside an email inbox, keyed by `link_id`: its settings
(`email_settings`: signature, read receipts; `email_alias_signatures`: one
signature per send-as alias) and its contacts sync tokens (`email_sync_tokens`). Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `just rust-test -p email_inbox_state_outbound`
