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
source: backfilled
---

# fix(email): move the draft to the new inbox when the sender is switched

[#3740](https://github.com/macro-inc/macro/pull/3740), merged 2026-06-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Switching the composer's sender re-sends the existing draft id against the newly selected inbox, but a draft lives in one inbox, so the draft save 404'd ("Message with id … not found"). `validate_existing_message` now resolves the draft across the caller's accessible inboxes (own + delegated): if it already lives in the sending inbox it's updated in place; if it lives elsewhere (the sender was switched) it's deleted there — along with its now-empty thread — and a fresh draft is created in the sending inbox, re-threaded via the reply target. This makes any (db_id, sender) the client sends self-correcting and applies to both the inline reply and the full composer.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
