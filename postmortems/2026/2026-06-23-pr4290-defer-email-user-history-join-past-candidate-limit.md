---
pr: 4290
title: "fix(email): defer email_user_history join past candidate LIMIT"
date: 2026-06-23
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/query.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/tests.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/test/dynamic_query.rs"
  - "rust/cloud-storage/macro_db_client/migrations/20260623200718_email_sent_index.sql"
severity: user-facing
source: backfilled
---

# fix(email): defer email_user_history join past candidate LIMIT

[#4290](https://github.com/macro-inc/macro/pull/4290), merged 2026-06-23.

## Symptom

`EXPLAIN ANALYZE` on a heavy sender (~4,400 candidate threads):

| | Before | After |
|---|---|---|
| `email_user_history` access | Seq Scan × 4,431 loops (~1.5s) | Index Scan × 100 loops (~0.5ms) |
| Total execution | ~2,420 ms | ~70 ms |

The remaining runtime is candidate generation, which is unchanged by this PR.

## Root cause

_not recorded_

## Fix

The dynamic thread-preview query (`dynamic_email_thread_cursor`) joined `email_user_history` (`uh`) to every *candidate* thread inside the candidate subquery — before the `LIMIT`. For high-volume senders this forced Postgres into a sequential-scan-per-loop of `email_user_history` (~9M rows filtered, ~1.5s), which dominated query runtime.

`uh` only supplies the `viewed_at` output column for most sort modes; it is part of the sort key only for `viewed_at` and `viewed_updated`. So for every other sort mode the join can be deferred until *after* the candidate `LIMIT`, running once per returned row (≤ page size) instead of once per candidate thread.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/tests.rs`

## Prior art

_not recorded_
