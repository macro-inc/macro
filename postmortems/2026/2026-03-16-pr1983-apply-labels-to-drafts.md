---
pr: 1983
title: "fix(email): Apply labels to drafts"
date: 2026-03-16
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email/src/domain/service/thread_labels.rs"
  - "rust/cloud-storage/email_service/src/api/email/threads/archived.rs"
  - "rust/cloud-storage/email_service/src/api/email/threads/seen.rs"
severity: user-facing
source: backfilled
---

# fix(email): Apply labels to drafts

[#1983](https://github.com/macro-inc/macro/pull/1983), merged 2026-03-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **thread_labels.rs**: Draft messages (no provider_id) are now separated from provider messages. Drafts are added directly to `successful_ids` for DB label updates instead of being skipped entirely. Gmail API calls are only made for provider messages.
- **archived.rs**: Drafts get their INBOX label added/removed in the DB when archiving/unarchiving, but are excluded from the Gmail API batch call since they don't exist in Gmail.
- **seen.rs**: Same pattern — drafts get their UNREAD label removed and read status updated in the DB, but aren't sent to the Gmail API.

Previously, label operations (TRASH, INBOX, UNREAD, etc.) completely skipped draft messages, which meant trashed threads with drafts would still appear in importance-filtered inbox queries because the draft messages never received the TRASH label.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
