---
pr: 1328
title: "fix(email): Show attachments of sent message during undo window"
date: 2026-02-04
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/MessageContainer.tsx"
  - "rust/cloud-storage/email_db_client/src/messages/get.rs"
  - "rust/cloud-storage/email_service/Cargo.toml"
severity: user-facing
source: backfilled
---

# fix(email): Show attachments of sent message during undo window

[#1328](https://github.com/macro-inc/macro/pull/1328), merged 2026-02-04.

## Symptom

_not recorded_

## Root cause

When a user sends an email with attachments, there's an undo window before the message is actually dispatched to Gmail. During this period, the sent message was displaying without its attachments, which could be confusing for users. Now the attachments are shown immediately using the draft attachment data.

## Fix

This PR fixes an issue where email attachments weren't visible on sent messages during the undo window period. Previously, attachments would only appear after the message was fully sent and received a provider ID from Gmail.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
