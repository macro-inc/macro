---
pr: 2029
title: "fix(email): cancel scheduled sends when trashing a thread"
date: 2026-03-18
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email/.sqlx/query-3b570b222c479d824a07d83d5af9bb51833195bf60052e04a1c754df22f57220.json"
  - "rust/cloud-storage/email/src/domain/models/label.rs"
  - "rust/cloud-storage/email/src/domain/ports.rs"
  - "rust/cloud-storage/email/src/domain/service/thread_labels.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/label.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/mod.rs"
severity: user-facing
source: enriched
---

# fix(email): cancel scheduled sends when trashing a thread

[#2029](https://github.com/macro-inc/macro/pull/2029), merged 2026-03-18.

## Symptom

A scheduled draft could still be sent after its thread was moved to trash.

## Root cause

`update_thread_labels_impl` in `email/src/domain/service/thread_labels.rs` applied the trash label without clearing scheduled sends for drafts in the thread.

## Fix

When trash is successfully applied, collect the affected draft IDs and cancel their scheduled sends. The Postgres implementation in `email/src/outbound/email_pg_repo/label.rs` deletes only unsent rows for those IDs and the current link.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1983](https://github.com/macro-inc/macro/pull/1983): Addressed applying thread labels to drafts, the path used for trashing here.
