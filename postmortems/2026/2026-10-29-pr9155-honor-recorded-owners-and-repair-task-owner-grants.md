---
pr: 9155
title: "fix(access-requests): honor recorded owners and repair task owner grants"
date: 2026-10-29
area: "access-requests"
crates:
  - "access_requests"
  - "macro_db_client"
paths:
  - "crates/access_requests/AGENTS.md"
  - "crates/access_requests/src/domain/service.rs"
  - "crates/access_requests/tests/workflow.rs"
  - "crates/macro_db_client/migrations/20261029215933_restore_task_owner_grants.sql"
severity: user-facing
source: enriched
---

# fix(access-requests): honor recorded owners and repair task owner grants

[#9155](https://github.com/macro-inc/macro/pull/9155), merged 2026-10-29.

## Symptom

An open task could reload every time the access poll disagreed with the document read about the owner's permission.

## Root cause

Access-request state relied on grant rows, while reads honored the recorded owner. A prior bulk upsert had left some owner grants downgraded to edit.

## Fix

`crates/access_requests/src/domain/service.rs` reports Owner for the recorded owner of documents, chats, and folders. `20261029215933_restore_task_owner_grants.sql` restores affected direct grants.

## How it was found

Development data showed tasks whose recorded owner had an edit grant.

## Prevention

`crates/access_requests/tests/workflow.rs` verifies that the recorded owner reports Owner over an edit grant.

## Prior art

- [#6343](https://github.com/macro-inc/macro/pull/6343): Corrected the bulk upsert that had left downgraded grants.
- [#9118](https://github.com/macro-inc/macro/pull/9118): Earlier frontend workaround for permission mismatches.
