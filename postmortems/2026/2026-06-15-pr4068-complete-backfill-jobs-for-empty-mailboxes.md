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
source: backfilled
---

# fix(email): complete backfill jobs for empty mailboxes

[#4068](https://github.com/macro-inc/macro/pull/4068), merged 2026-06-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Backfill jobs are only finalized when a finished thread bumps the Redis counter to the job total, so a mailbox with zero threads stayed `InProgress` forever — leaving the inbox syncing and blocking resyncs (one in-flight job per link). `init_backfill` now completes the job directly when `total_threads == 0`, and `list_threads` does the same when the job retrieves no threads at all (covers a stale/approximate Gmail profile count). Closes `019eb3d0-de70-758e-98aa-fbb1f4584964`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
