---
pr: 593
title: "fix(email-service): Use message send times for search"
date: 2025-12-12
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_db_client/.sqlx/query-42d05e1c196ce37f6035ddea8be8cbbbd11313b1833204ca91863d34e89d716e.json"
  - "rust/cloud-storage/email_db_client/.sqlx/query-f51181a381e07ff3703344b25b69e9874cad020c4970a3e892b9a747ed6a35e2.json"
  - "rust/cloud-storage/email_db_client/src/user_history/mod.rs"
severity: user-facing
source: enriched
---

# fix(email-service): Use message send times for search

[#593](https://github.com/macro-inc/macro/pull/593), merged 2025-12-12.

## Symptom

Email search could show thread timestamps based on when message rows were created instead of when messages were sent.

## Root cause

In `email_db_client/src/user_history/mod.rs`, `get_thread_summary_info` computed both ends of the thread's date range from `m.created_at`, the row creation timestamp.

## Fix

Compute the first and last timestamps from the minimum and maximum `sent_at` on non-draft messages. The query falls back to the corresponding `updated_at` aggregate when no send timestamp is available.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
