---
pr: 2609
title: "fix(frecency): clean up stale transaction in poller to prevent deadlock"
date: 2026-04-15
area: "frecency"
crates: []
paths:
  - "rust/cloud-storage/frecency/src/outbound/postgres.rs"
  - "rust/cloud-storage/frecency/src/outbound/postgres/tests.rs"
severity: user-facing
source: enriched
---

# fix(frecency): clean up stale transaction in poller to prevent deadlock

[#2609](https://github.com/macro-inc/macro/pull/2609), merged 2026-04-15.

## Symptom

After a processing failure, subsequent frecency polls could not acquire the lock and the connection stayed idle in a transaction.

## Root cause

`FrecencyPgProcessor` kept the transaction and its advisory lock in the mutex if processing failed between `get_unprocessed_events` and `mark_processed`.

## Fix

In `frecency/src/outbound/postgres.rs`, take and roll back a stale transaction at the start of the next poll. The next transaction can then acquire the advisory lock.

## How it was found

_not recorded_

## Prevention

`frecency/src/outbound/postgres/tests.rs` adds `test_stale_transaction_is_cleaned_up` and updates `it_cannot_be_read_concurrently` to use separate processor instances and assert `DbLockErr`.

## Prior art

None found.
