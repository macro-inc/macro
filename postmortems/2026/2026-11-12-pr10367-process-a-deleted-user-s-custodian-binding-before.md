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
source: backfilled
---

# fix(email): process a deleted user's custodian binding before the owner's

[#10367](https://github.com/macro-inc/macro/pull/10367), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

When a user is deleted, the link manager removes every inbox binding tied to that user's credentials. If the deleted credentials matched both the owner of an inbox and a custodian of the same inbox under a different account, the two bindings were processed in whatever order the database returned them, and the two orders ended differently:

- custodian first: the custodian is detached, the inbox is rebound to a remaining custodian or marked for reauthentication, then the owner is handled;
- owner first: the inbox is disconnected at once, and the custodian's detach and rebind are skipped.

The query had no ordering, and Postgres 14 and 18 returned different orders on the same rows. The rows arise when someone connects a mailbox whose address belongs to another existing account.

## Fix

```
 repository: bindings for the deleted credentials, each tagged custodian or owner
 service:    sort per inbox, custodian before owner (then by account, for determinism)
             one binding per inbox and account
             then the existing removal for each, unchanged
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
