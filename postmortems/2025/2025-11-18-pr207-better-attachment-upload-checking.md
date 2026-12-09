---
pr: 207
title: "fix(email-service): Better attachment upload checking"
date: 2025-11-18
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/pubsub/webhook/operations/upsert_message.rs"
  - "rust/cloud-storage/gmail_client/src/watch.rs"
  - "rust/cloud-storage/models_email/src/gmail/error.rs"
severity: user-facing
source: enriched
---

# fix(email-service): Better attachment upload checking

[#207](https://github.com/macro-inc/macro/pull/207), merged 2025-11-18.

## Symptom

The email webhook checked for uploadable attachments even on messages with no attachments.

## Root cause

The upload eligibility condition in `upsert_message` checked the account and feature flag without checking `message.attachments`.

## Fix

`upsert_message.rs` counts the incoming attachments and requires a positive count before checking for uploadable attachments. `GmailError` also includes the API error detail in its display output.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
