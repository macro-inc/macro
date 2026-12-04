---
pr: 705
title: "fix(email-service): Slow `/seen` endpoint"
date: 2025-12-18
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_db_client/src/messages/update.rs"
  - "rust/cloud-storage/email_db_client/src/threads/update.rs"
  - "rust/cloud-storage/email_service/src/api/email/threads/seen.rs"
severity: user-facing
source: backfilled
---

# fix(email-service): Slow `/seen` endpoint

[#705](https://github.com/macro-inc/macro/pull/705), merged 2025-12-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`/seen` endpoint is slow because it hits gmail api to remove the `UNREAD` label on messages in the thread that we are marking as seen. We had [similar issues](https://github.com/macro-inc/macro-api/pull/2248) with the`/archived` endpoint. Making the same fix here, which is calling the gmail-api async after the endpoint returns a response. If the call to gmail API fails, we then rollback the changes we made to the message labels in the database. In my testing this reduces response times from ~400ms to ~100ms when calling from the FE.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
