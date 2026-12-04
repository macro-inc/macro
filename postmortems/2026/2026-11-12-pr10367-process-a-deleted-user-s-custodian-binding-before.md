---
pr: 10367
title: "fix(email): process a deleted user's custodian binding before the owner's"
date: 2026-11-12
area: "email"
crates:
  - "email"
paths:
  - ".sqlx/query-2c91961617079ed2663dcdec5a3d8e845ef3ad62e45cf053378041581b66b5c8.json"
  - ".sqlx/query-debd6be350106bb9db3de594064ad37b98fd253850f9de4645324dffbb2c97ca.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox/lifecycle.rs"
  - "crates/email/src/domain/mailbox/lifecycle/test.rs"
  - "crates/email/src/outbound/mailbox_pg/lifecycle.rs"
  - "crates/email/src/outbound/mailbox_pg/lifecycle/test.rs"
severity: user-facing
source: enriched
---

# fix(email): process a deleted user's custodian binding before the owner's

[#10367](https://github.com/macro-inc/macro/pull/10367), merged 2026-11-12.

## Symptom

Deleting a user could disconnect an inbox before its custodian relationship was detached, skipping cleanup or rebinding.

## Root cause

The query returned matching owner and custodian bindings without a stable order, and the domain processed them in that order.

## Fix

`mailbox_pg/lifecycle.rs` returns each relationship's kind. The domain in `mailbox/lifecycle.rs` handles custodian bindings before owners per link and deduplicates repeated actors.

## How it was found

_not recorded_

## Prevention

`crates/email/src/domain/mailbox/lifecycle/test.rs` and `crates/email/src/outbound/mailbox_pg/lifecycle/test.rs` cover binding order and deduplication.

## Prior art

None found.
