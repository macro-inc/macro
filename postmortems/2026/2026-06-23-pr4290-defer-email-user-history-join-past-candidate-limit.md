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
source: enriched
---

# fix(email): defer email_user_history join past candidate LIMIT

[#4290](https://github.com/macro-inc/macro/pull/4290), merged 2026-06-23.

## Symptom

Email thread previews were slow for high-volume senders.

## Root cause

`dynamic_email_thread_cursor` joined `email_user_history` before the candidate limit for every sort mode, even when the join supplied only an output column.

## Fix

`dynamic/query.rs` joins history after limiting the candidate set for non-viewed sorts and leaves it inline when viewed time controls ordering or pagination. The migration adds a concurrent index on thread and link IDs.

## How it was found

The PR body reports a query plan with repeated sequential scans of email user history.

## Prevention

`rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/tests.rs` checks join placement for updated and viewed sorts. `rust/cloud-storage/email/src/outbound/email_pg_repo/test/dynamic_query.rs` checks the projected view time.

## Prior art

None found.
