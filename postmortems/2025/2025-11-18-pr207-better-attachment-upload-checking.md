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
source: backfilled
---

# fix(email-service): Better attachment upload checking

[#207](https://github.com/macro-inc/macro/pull/207), merged 2025-11-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Only do the expensive check for uploadable attachments on message upsert if the message has attachments.

Improve APIError logging in gmail-client for unrelated issue.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
