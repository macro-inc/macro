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
source: enriched
---

# fix(email): Show attachments of sent message during undo window

[#1328](https://github.com/macro-inc/macro/pull/1328), merged 2026-02-04.

## Symptom

A sent email's attachments were missing during the undo-send window and appeared only after the provider assigned a message ID.

## Root cause

`convert_db_messages_to_service_concurrent` in `email_db_client/src/messages/get.rs` loaded draft attachments only for messages still marked as drafts.

## Fix

Fetch draft attachments for any message without a provider ID. Render `attachments_draft` in the email `MessageContainer.tsx` so attachments show while the send is pending.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
