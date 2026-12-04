---
pr: 3740
title: "fix(email): move the draft to the new inbox when the sender is switched"
date: 2026-06-03
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "rust/cloud-storage/.sqlx/query-8d8e2f6bf38b4b18f2b47c282a351aee78b249f6d66133c572c39a7ca8e11024.json"
  - "rust/cloud-storage/.sqlx/query-e8bf9c53f71988ac7364aef5680e3cb74f7ddc5bacda3caf78db4b8672a8cf72.json"
  - "rust/cloud-storage/email/fixtures/email_draft.sql"
  - "rust/cloud-storage/email/src/domain/ports.rs"
  - "rust/cloud-storage/email/src/domain/service/draft.rs"
  - "rust/cloud-storage/email/src/domain/service/thread.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/message.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/mod.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/test/draft.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/thread.rs"
severity: user-facing
source: enriched
---

# fix(email): move the draft to the new inbox when the sender is switched

[#3740](https://github.com/macro-inc/macro/pull/3740), merged 2026-06-03.

## Symptom

Changing the sender inbox in an email draft could make the next save return 404 for the draft's existing message ID.

## Root cause

`validate_existing_message` resolved a draft only within the selected inbox, although drafts remain attached to the inbox that created them.

## Fix

Resolve existing drafts across the caller's accessible inboxes. Update in place for the same inbox or delete the old draft and its empty thread and recreate it in the selected inbox with the reply target. In `BaseInput.tsx`, save immediately when the sender changes.

## How it was found

The PR body records the save error after switching senders.

## Prevention

`email/fixtures/email_draft.sql` adds a draft that is the only message in its thread.

## Prior art

None found.
