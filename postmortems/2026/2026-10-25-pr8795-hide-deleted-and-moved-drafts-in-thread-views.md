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
source: enriched
---

# fix(email): hide deleted and moved drafts in thread views

[#8795](https://github.com/macro-inc/macro/pull/8795), merged 2026-10-25.

## Symptom

Deleted or moved Outlook drafts resurfaced in thread views and blocked available message actions.

## Root cause

The two paginated thread readers included provider-missing draft tombstones. Cached snapshots could also include drafts with a `DELETED` operation.

## Fix

The backend readers in `email_pg_repo/thread.rs` and `messages/get_parsed.rs` filter out missing drafts. `thread-messages.ts` excludes deleted operations before building its draft map.

## How it was found

_not recorded_

## Prevention

`email_pg_repo/draft_transfer/test.rs` checks both backend readers after deletion and transfer, and `thread-messages.test.ts` checks cached deleted drafts.

## Prior art

None found.
