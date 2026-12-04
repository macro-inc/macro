---
pr: 378
title: "fix(email): properly set the sender on email notification"
date: 2025-12-01
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/pubsub/webhook/operations/upsert_message.rs"
  - "rust/cloud-storage/macro_user_id/src/user_id.rs"
severity: user-facing
source: backfilled
---

# fix(email): properly set the sender on email notification

[#378](https://github.com/macro-inc/macro/pull/378), merged 2025-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The notification `sender_id` on `new_email` notifications was being set to the id of the email link not to the person who sent the email.

Further along in the notification pipeline we filter out `sender_id` from the list of notification recipients. Since normally we wouldn't want the "sender" of a notification to receive their own notification.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
