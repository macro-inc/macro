---
pr: 608
title: "fix(email-service): Notify for new messages after attachment upload"
date: 2025-12-12
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/pubsub/webhook/operations/upsert_message.rs"
severity: user-facing
source: backfilled
---

# fix(email-service): Notify for new messages after attachment upload

[#608](https://github.com/macro-inc/macro/pull/608), merged 2025-12-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Don't notify users of new messages until after attachment upload. Prevents race condition where attachment hasn't been uploaded by the time the user gets the email notification.

this doesn't cover the edge case where the user is spam refreshing soup, in that case they could open the message before the attachments are uploaded, but peter and i agreed that's an edge case not worth worrying about right now. as long as the connection gateway refresh message and notification aren't sent until after upload it's good enough for now

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
