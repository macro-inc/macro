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
source: backfilled
---

# fix(email): cancel scheduled sends when trashing a thread

[#2029](https://github.com/macro-inc/macro/pull/2029), merged 2026-03-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When a user trashes a thread that contains a draft with a scheduled send, the scheduled send was not being cancelled. This meant the draft could still be sent after the thread was moved to trash.

This adds a TRASH label side effect to the `update_thread_labels` endpoint: when adding the TRASH label, any unsent scheduled messages for draft messages in the thread are deleted from `email_scheduled_messages`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
