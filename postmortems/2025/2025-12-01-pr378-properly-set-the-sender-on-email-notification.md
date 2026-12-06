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
source: enriched
---

# fix(email): properly set the sender on email notification

[#378](https://github.com/macro-inc/macro/pull/378), merged 2025-12-01.

## Symptom

Email notifications identified the mailbox owner as the sender.

## Root cause

In `send_notifications`, `sender_id` came from `link.macro_id` even though the sender label came from the message's sender contact.

## Fix

`send_notifications` uses the same sender contact for the display label and sender ID. The new `MacroUserIdStr::try_from_email` in `rust/cloud-storage/macro_user_id/src/user_id.rs` converts the contact's address, and the notification omits the sender ID if the contact is absent or conversion fails.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
