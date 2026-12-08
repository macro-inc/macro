# email_contacts

## What it is

Part of the Email feature: the `email_contacts` and `email_message_recipients`
tables — the contacts a message names, the provider's contact sync, and the
contact reads mail, search and CRM population run. `core` holds the policy
(name normalization, first-name-wins dedupe, which synced addresses are kept,
which reads drop automated addresses) behind the `MessageContactRows` and
`SyncedContactRows` ports; `outbound` holds the SQL. Layers: core/outbound.

## Boundaries

- No other crate writes these tables. Callers that must commit recipients with
  their message pass their own connection
  (`upsert_message::upsert_message_recipients`); there is no unit of work.
- Outbound returns `sqlx::Error`, not a wrapped report: callers classify the
  SQLSTATE by finding the `sqlx::Error` in the cause chain.
- Callers map provider contacts to rows (`email_db_client::parse`, which
  clamps names to the column) before `upsert_sync::upsert_contacts`.

## Checks

- `cargo test -p email_contacts_core -p email_contacts_outbound` (`SQLX_OFFLINE`
  unset, migrated MacroDB).

## Gotchas

- Lock order lives in the outbound statements: inserts sort by
  `(link_id, email)`, name fills by contact id. Keep it when adding a writer.
- A message's addresses are lowercased before lookup and the first name seen
  wins; a contact's stored name is only filled when it is null.
