---
pr: 608
title: "fix(email-service): Notify for new messages after attachment upload"
date: 2025-12-12
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/pubsub/webhook/operations/upsert_message.rs"
severity: user-facing
source: enriched
---

# fix(email-service): Notify for new messages after attachment upload

[#608](https://github.com/macro-inc/macro/pull/608), merged 2025-12-12.

## Symptom

A new email could arrive in the inbox or trigger a notification while its attachments were still uploading.

## Root cause

`upsert_message` awaited `cg_refresh_email` and `notify_for_new_messages` before it awaited `handle_attachment_upload`.

## Fix

`upsert_message.rs` awaits attachment upload before triggering the inbox refresh or notifying downstream services. The new order ensures those signals follow a successful upload step.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#207](https://github.com/macro-inc/macro/pull/207): Added the attachment-count gate to the same message upsert path.
