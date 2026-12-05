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
source: enriched
---

# fix(email-service): Use oldest message for subject in search thread histories endpoint

[#650](https://github.com/macro-inc/macro/pull/650), merged 2025-12-16.

## Symptom

Email search results could show a reply subject, including a `Re:` prefix, for the thread.

## Root cause

`get_thread_summary_info` took the thread subject from the latest message used to build the summary.

## Fix

`email_db_client/src/user_history/mod.rs` selects the thread subject separately from the first message, prioritizing non-drafts with a send time. Search hydration receives the original subject even when the latest message has a different one.

## How it was found

_not recorded_

## Prevention

`get_thread_summary_info_subject_is_from_earliest_message` in `email_db_client/src/user_history/test.rs` uses `email_db_client/fixtures/get_thread_summary_info.sql` to verify the original subject wins over the reply subject.

## Prior art

None found.
