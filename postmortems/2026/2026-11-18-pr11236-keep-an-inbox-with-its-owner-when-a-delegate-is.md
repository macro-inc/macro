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
source: enriched
---

# fix(email): keep an inbox with its owner when a delegate is deleted

[#11236](https://github.com/macro-inc/macro/pull/11236), merged 2026-11-18.

## Symptom

Deleting a delegate's account could disconnect and purge another user's Outlook inbox when the delegate held its sync credentials.

## Root cause

`bindings_for_deleted_user` in `mailbox_pg/lifecycle.rs` treated the credential holder as the owner and emitted both bindings.

## Fix

Require the owner's actual account identity before creating an owner binding. Detach a deleted custodian and use another grant or request reconnection while preserving the inbox.

## How it was found

_not recorded_

## Prevention

Replace double-match tests with delegation cases in `mailbox_pg/lifecycle/test.rs` and add an end-to-end case in `crates/email_e2e/tests/state_delegation.rs`.

## Prior art

- [#10367](https://github.com/macro-inc/macro/pull/10367): Earlier change to how account deletion processed custodian and owner bindings.
