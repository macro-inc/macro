---
pr: 9286
title: "fix(email): let users trash an Outlook draft right after it autosaves"
date: 2026-11-01
area: "email"
crates:
  - "email"
paths:
  - ".sqlx/query-70074b9300d224c8f60445a89834b39f5d641e76099a633999bc0583d4c68474.json"
  - ".sqlx/query-8f79723e03feac3b2c758fcd2ca090c2570443650ed036c84d2213b38416ab45.json"
  - ".sqlx/query-bc3d7668db5f473f6a35cb237c9162548a4f80ec6414d9e1f42a8b7374603ef6.json"
  - ".sqlx/query-c5e81a2428957d4ae7ecbb8321c92d62aaef2751bdda44847d78b7cd8104d3ed.json"
  - ".sqlx/query-ecf3a30d7bfcfbda69fcf33c68fb8a009d907ae570d8b388b2880fbd564913f1.json"
  - "crates/email/src/outbound/email_pg_repo/message.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts/test.rs"
severity: user-facing
source: enriched
---

# fix(email): let users trash an Outlook draft right after it autosaves

[#9286](https://github.com/macro-inc/macro/pull/9286), merged 2026-11-01.

## Symptom

Trashing an Outlook draft shortly after autosave could fail and leave the draft waiting for a manual retry.

## Root cause

`delete_draft_message` rejected discard while the Outlook worker held a write lease, returning a delivery conflict.

## Fix

Record an Outlook discard while the save lease is active so the worker can finish that save first. In `mailbox_pg/drafts.rs`, release or reset the relevant checkpoint so the queued discard can proceed.

## How it was found

_not recorded_

## Prevention

`email/src/outbound/mailbox_pg/drafts/test.rs` verifies that a discard requested during an active save runs after the write.

## Prior art

None found.
