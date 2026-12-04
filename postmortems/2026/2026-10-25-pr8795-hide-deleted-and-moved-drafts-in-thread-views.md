---
pr: 8795
title: "fix(email): hide deleted and moved drafts in thread views"
date: 2026-10-25
area: "email"
crates:
  - "email"
  - "email_db_client"
  - "web"
paths:
  - ".sqlx/query-7bf645e30d4dbb7e81972ce7d39f0a46d639cb96b5ae0ff190b6eb105251bb07.json"
  - ".sqlx/query-da79c6faa2e707ce41d41703e860fefea0c87b389fd2bfb058ad459116e55263.json"
  - "apps/web/src/features/email-thread/core/thread-messages.test.ts"
  - "apps/web/src/features/email-thread/core/thread-messages.ts"
  - "crates/email/src/outbound/email_pg_repo/draft_transfer/test.rs"
  - "crates/email/src/outbound/email_pg_repo/thread.rs"
  - "crates/email_db_client/src/messages/get_parsed.rs"
severity: user-facing
source: backfilled
---

# fix(email): hide deleted and moved drafts in thread views

[#8795](https://github.com/macro-inc/macro/pull/8795), merged 2026-10-25.

## Symptom

_not recorded_

## Root cause

Deleted or moved Outlook drafts came back in thread views. The ghost draft carried a `DELETED` operation, so it blocked Reply, Forward, Delete, and Send in that thread.

Deleting an Outlook draft, or moving a draft to another inbox, keeps the row as a tombstone marked `mailbox_state.provider_missing`, so a delayed sync page cannot bring it back. Thread metadata already treats these rows as absent. The two thread page queries still returned them, and the web then chose the deleted draft as the reply draft.

## Fix

- `messages_by_thread_id_paginated` in `crates/email` and `get_paginated_parsed_messages_by_thread_id` in `crates/email_db_client` skip drafts marked `provider_missing`. Both need it, because `email_service` calls the `email_db_client` query directly. Received and sent messages are unchanged. Only thread reads use these queries. Sync and reconciliation do not.
- `selectThreadMessages` drops messages whose operation is `DELETED` before it builds the reply draft map. A cached thread snapshot can still hold such a draft after the server stops returning it.
- A sqlx test drives the real delete and transfer writers on an Outlook thread and checks both queries. The Gmail destination thread keeps its live draft. A web test checks that a deleted draft never becomes the reply draft.
- The `.sqlx` entries for the two queries are regenerated.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-thread/core/thread-messages.test.ts`

## Prior art

_not recorded_
