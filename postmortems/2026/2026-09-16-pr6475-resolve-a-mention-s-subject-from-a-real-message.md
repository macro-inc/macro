---
pr: 6475
title: "fix(email): resolve a mention's subject from a real message, not a draft"
date: 2026-09-16
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/Block.tsx"
  - "apps/web/src/lib/queries/email/thread-subject.test.ts"
  - "apps/web/src/lib/queries/email/thread-subject.ts"
  - "apps/web/src/lib/queries/preview/fetchers.ts"
severity: user-facing
source: backfilled
---

# fix(email): resolve a mention's subject from a real message, not a draft

[#6475](https://github.com/macro-inc/macro/pull/6475), merged 2026-09-16.

## Symptom

_not recorded_

## Root cause

The mention preview fetches the thread via `getThread` with `limit: 1` and reads
`thread.messages[0].subject`. Threads come back newest-first, so `messages[0]` is
not a safe proxy for the subject:

- An unsent **draft reply** carries `sent_at = now`, `internal_date_ts = NULL`,
  and usually no subject. `COALESCE(internal_date_ts, sent_at, created_at) DESC`
  sorts it to the head, so `messages[0].subject` is null → "No Subject".
- For a **non-owner** viewing the mention, that single newest draft is filtered
  out server-side (`is_owner || !is_draft`), leaving `messages` empty — same
  result.

The earlier fix (#6120) reordered `messages_by_thread_id_paginated` to keep a
*dateless, older* subjectless message from floating to the top. It doesn't cover
this case: the subjectless draft is dateless **and newest**, so it still lands at
`messages[0]` (adding `sent_at` to the `COALESCE` actually anchors it there). It
also never touched the frontend's `messages[0].subject` assumption, and no
ordering change can help the non-owner's empty page.

## Fix

Stop treating `messages[0]` as the thread's subject. `representativeThreadMessage`
picks the newest **non-draft** message that has a subject, then any message with a
subject, and only falls back to the newest message when the thread genuinely has
none. The preview now fetches a page (`DEFAULT_THREAD_MESSAGES_LIMIT`) instead of a
single message so a real subject-bearing message is available to choose.

`fetchEmailPreviews` derives both the subject and the sender from that
representative message (previously the raw newest message, i.e. the draft author
in the failing case). The email block header shared the same `messages[0]`
assumption and now uses the same resolver.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/email/thread-subject.test.ts`

## Prior art

_not recorded_
