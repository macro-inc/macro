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
source: backfilled
---

# fix(email): stop inbox reconnect from self-deleting the link

[#4093](https://github.com/macro-inc/macro/pull/4093), merged 2026-06-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Reconnecting an email inbox after disconnect landed on an empty inbox. The connect rate-limit guard created the link then hard-deleted it on `TooManyJobs` (and counted the user's own cancelled jobs), so a double-fired/rate-limited reconnect destroyed the freshly created link; the check now runs before link/watch creation and excludes terminal (`Cancelled`/`Failed`) jobs. Also recover from Gmail's one-watch-per-mailbox `400` by stopping the stale leftover watch and retrying `register_watch` once.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
