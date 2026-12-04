---
pr: 4093
title: "fix(email): stop inbox reconnect from self-deleting the link"
date: 2026-06-15
area: "email"
crates: []
paths:
  - "rust/cloud-storage/.sqlx/query-2237ef2e86f1c48cef5ebd2fe896c84624135cd808de26975538992ca7d3b69f.json"
  - "rust/cloud-storage/email_db_client/src/backfill/job/get.rs"
  - "rust/cloud-storage/email_db_client/src/backfill/job/get/test.rs"
  - "rust/cloud-storage/email_service/src/api/email/init.rs"
  - "rust/cloud-storage/email_service/src/pubsub/link_manager/process.rs"
  - "rust/cloud-storage/email_service/src/util/gmail/auth.rs"
  - "rust/cloud-storage/gmail_client/src/watch.rs"
severity: user-facing
source: enriched
---

# fix(email): stop inbox reconnect from self-deleting the link

[#4093](https://github.com/macro-inc/macro/pull/4093), merged 2026-06-15.

## Symptom

Reconnecting a previously disconnected inbox could leave an empty inbox.

## Root cause

`email_service/src/api/email/init.rs` checked the backfill limit after making the link and deleted it on `TooManyJobs`. The recent-job query also counted cancelled and failed jobs.

## Fix

Check the rate limit before link and watch creation and exclude cancelled and failed jobs. Recover from a stale watch by stopping it and retrying registration once.

## How it was found

_not recorded_

## Prevention

`email_db_client/src/backfill/job/get/test.rs` verifies that the recent-job query excludes cancelled, failed, old, and other-user jobs.

## Prior art

None found.
