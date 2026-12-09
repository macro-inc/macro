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
source: enriched
---

# fix(email-service): Slow `/seen` endpoint

[#705](https://github.com/macro-inc/macro/pull/705), merged 2025-12-18.

## Symptom

The email thread `/seen` request took about 400 ms in frontend testing.

## Root cause

The handler in `email_service/src/api/email/threads/seen.rs` waited for Gmail to remove the `UNREAD` label before responding.

## Fix

The handler applies the database read-state changes and moves the Gmail call off the response path. If the background call fails, it rolls back the local label changes. The PR reports around 100 ms after the change.

## How it was found

Frontend timing measured the endpoint before and after moving the provider request off the response path.

## Prevention

No new regression test added.

## Prior art

None found.
