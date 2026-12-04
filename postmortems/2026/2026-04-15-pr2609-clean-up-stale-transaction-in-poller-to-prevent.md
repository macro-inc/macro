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
source: backfilled
---

# fix(frecency): clean up stale transaction in poller to prevent deadlock

[#2609](https://github.com/macro-inc/macro/pull/2609), merged 2026-04-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- If processing failed between `get_unprocessed_events` and `mark_processed`, the transaction (and its `pg_try_advisory_xact_lock`) leaked in the mutex. Every subsequent poll then failed to acquire the lock, leaving the connection idle-in-transaction indefinitely.
- Fix: `get_unprocessed_events` now rolls back any stale transaction at the start before beginning a new one. This is sufficient because the polling loop always calls it first each cycle.
- Updated `it_cannot_be_read_concurrently` test to use two separate processor instances (the real concurrent scenario) and added `test_stale_transaction_is_cleaned_up` regression test.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/frecency/src/outbound/postgres/tests.rs`

## Prior art

_not recorded_
