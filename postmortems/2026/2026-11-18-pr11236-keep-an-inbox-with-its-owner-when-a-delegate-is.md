---
pr: 11236
title: "fix(email): keep an inbox with its owner when a delegate is deleted"
date: 2026-11-18
area: "email"
crates:
  - "email"
  - "email_e2e"
paths:
  - ".sqlx/query-4dd3bd0f8da1cef623b93cd1e1a2d7c969be1ded5cbb4edf30c739923a780dfb.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox/lifecycle.rs"
  - "crates/email/src/outbound/mailbox_pg/lifecycle.rs"
  - "crates/email/src/outbound/mailbox_pg/lifecycle/test.rs"
  - "crates/email_e2e/coverage/checks.tsv"
  - "crates/email_e2e/coverage/proofs.tsv"
  - "crates/email_e2e/tests/state_delegation.rs"
severity: user-facing
source: backfilled
---

# fix(email): keep an inbox with its owner when a delegate is deleted

[#11236](https://github.com/macro-inc/macro/pull/11236), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

When two Macro accounts connect the same Outlook mailbox, the second
connection points the inbox at the second user's Microsoft grant:
`email_links.fusionauth_user_id` names whoever holds the credentials the inbox
syncs with, and that user gets a custodian row and an access edge to the
owner's inbox. A custody transfer does the same.

Account deletion read that column as ownership. Deleting the second user's
account returned two bindings for them on the owner's inbox, custodian and
owner, and the owner binding disconnected the inbox: every grant revoked, the
link and its synced mail purged, and the owner left with no inbox. Nothing is
deleted at Microsoft; the owner had to connect the mailbox again.

## Fix

- `bindings_for_deleted_user` (`mailbox_pg/lifecycle.rs`) returns an owner
  binding only when the inbox belongs to the deleted user's own account, or
  that account row is already gone (the deletion webhook removes it alongside
  the queue message). Holding the credentials of another account's inbox is
  only a custodian binding.
- Deleting such a user now detaches them: their access edge and grant go, and
  the inbox moves to another custodian's grant (the owner's, when the owner
  connected first) or asks its owner to reconnect. The inbox and its mail
  stay.
- The three `deleted_user_double_match_*` tests that pinned the disconnect are
  replaced by tests for a delegate holding the credentials (with and without a
  replacement custodian), a holder with no custodian row, and an owner whose
  account row is deleted before or after the lookup.
- `outlook_deleting_a_delegate_leaves_the_owner_their_inbox` in
  `crates/email_e2e/tests/state_delegation.rs`, with its rows in
  `coverage/checks.tsv` and `coverage/proofs.tsv`.
- Port doc comment, `crates/email/AGENTS.md` gotcha, and the `.sqlx` entry for
  the changed query.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/email_e2e/tests/state_delegation.rs`

## Prior art

_not recorded_
