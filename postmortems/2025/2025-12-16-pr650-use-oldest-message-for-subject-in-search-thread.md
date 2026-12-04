---
pr: 650
title: "fix(email-service): Use oldest message for subject in search thread histories endpoint"
date: 2025-12-16
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_db_client/.sqlx/query-5c235a72a986b83ee63c6fb7eea31d43d23d94a8a007c9e298aa4e3651e5589e.json"
  - "rust/cloud-storage/email_db_client/.sqlx/query-b14a0b4df422aeacd17d6d4652f01696e684b2c10fbc4cfe92e07db8fb8ef1c4.json"
  - "rust/cloud-storage/email_db_client/fixtures/get_thread_summary_info.sql"
  - "rust/cloud-storage/email_db_client/src/user_history/mod.rs"
  - "rust/cloud-storage/email_db_client/src/user_history/test.rs"
severity: user-facing
source: backfilled
---

# fix(email-service): Use oldest message for subject in search thread histories endpoint

[#650](https://github.com/macro-inc/macro/pull/650), merged 2025-12-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Return the subject of the first (oldest) message of the email thread in the endpoint search uses to hydrate results. This will ensure the subject doesn't have any `Re:` s inside of it.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
