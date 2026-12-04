---
pr: 4068
title: "fix(email): complete backfill jobs for empty mailboxes"
date: 2026-06-15
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/pubsub/backfill/increment_counters.rs"
  - "rust/cloud-storage/email_service/src/pubsub/backfill/init.rs"
  - "rust/cloud-storage/email_service/src/pubsub/backfill/list_threads.rs"
severity: user-facing
source: enriched
---

# fix(email): complete backfill jobs for empty mailboxes

[#4068](https://github.com/macro-inc/macro/pull/4068), merged 2026-06-15.

## Symptom

Backfilling an empty mailbox left it syncing indefinitely and prevented another sync.

## Root cause

Backfill completion depended on a finished thread incrementing the Redis counter. An empty mailbox never reached that path.

## Fix

Call `handle_job_completed` directly from `init.rs` if the reported total is zero. In `list_threads.rs`, also complete the job if no threads were retrieved and clear its progress entry.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
