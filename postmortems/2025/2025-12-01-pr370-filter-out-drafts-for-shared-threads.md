---
pr: 370
title: "fix(email-service): Filter out drafts for shared threads"
date: 2025-12-01
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/api/email/threads/get.rs"
severity: user-facing
source: backfilled
---

# fix(email-service): Filter out drafts for shared threads

[#370](https://github.com/macro-inc/macro/pull/370), merged 2025-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When viewing a thread that was shared with you, we should not include the thread owner's draft emails.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
