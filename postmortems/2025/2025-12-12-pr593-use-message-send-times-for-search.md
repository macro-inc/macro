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
source: backfilled
---

# fix(email-service): Use message send times for search

[#593](https://github.com/macro-inc/macro/pull/593), merged 2025-12-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Don't use `created_at` / `updated_at` as these are referring to the table rows themselves, not the time the message itself was created at or updated at. Fall back to using them if there is no sent_at value for the thread (aka if the thread is only drafts).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
