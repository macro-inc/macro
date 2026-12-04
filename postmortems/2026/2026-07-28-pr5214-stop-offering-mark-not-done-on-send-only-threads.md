---
pr: 5214
title: "fix(email): stop offering mark-not-done on send-only threads"
date: 2026-07-28
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/BottomReplyButtons.tsx"
  - "apps/web/src/features/block-email/component/Email.tsx"
  - "apps/web/src/features/block-email/component/EmailContext.tsx"
  - "apps/web/src/features/block-email/component/TopBar.tsx"
  - "apps/web/src/features/block-email/util/emailHotkeys.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-not-done-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-not-done-action.ts"
  - "apps/web/src/lib/queries/email/thread.ts"
severity: user-facing
source: backfilled
---

# fix(email): stop offering mark-not-done on send-only threads

[#5214](https://github.com/macro-inc/macro/pull/5214), merged 2026-07-28.

## Symptom

Doneness for an email thread is derived, not stored. `inbox_visible` is recomputed server-side as "some message has INBOX and not SENT" (`crates/email_db_client/src/threads/update.rs:295`), and the inbox view additionally requires an inbound message (`crates/email/src/outbound/email_pg_repo/dynamic/filters.rs:939`):

```sql
AND t.inbox_visible = TRUE AND t.latest_inbound_message_ts IS NOT NULL
```

A thread the user only ever sent from satisfies neither, so `done` (`!inboxVisible`) is permanently `true` — yet the UI still offered "Mark as not done", which unarchives. `PATCH /email/threads/{id}/archived {value:false}` then:

- writes `inbox_visible = true`, bypassing the derivation that says it can't be true;
- treats every message *lacking* the INBOX label as affected — i.e. **all** of the sent messages — and adds INBOX to them;
- enqueues one gmail_op per message, so the user's own sent mail gets filed into their Gmail inbox.

The thread still never appears in Macro's inbox (the `latest_inbound_message_ts` gate), and `inbox_visible` reverts to `false` the next time anything triggers `update_thread_metadata`. So the visible outcome is "nothing happened" while the Gmail-side label change persists.

## Root cause

_not recorded_

## Fix

Gate the reversal on the thread actually having an inbound message.

**Thread view** — `ApiThread` already carries `latest_inbound_message_ts`, so this is exact. A new `canMarkThreadNotDone` on `EmailContext` guards `markThreadNotDone()`, which blocks both the entity path and the direct `archiveMutation` fallback; the desktop and mobile toggles plus the `shift+E` hotkey drop out for send-only threads. The toggle is hidden rather than disabled because `archiveThread()` already early-returns for these threads — neither direction did anything.

**Soup rows** — the preview/soup payload carries no inbound field, so `canExecute` can't be made accurate synchronously. `makeMarkNotDoneAction` instead resolves each thread at execute time through a new `threadCanBeMarkedNotDone()`, which reuses `fetchAndCacheThread` (free for an already-open thread, 5-minute `staleTime`, network only for never-opened rows). Ineligible threads are dropped from the batch, and if none survive a toast explains instead of firing the archive call. A failed lookup resolves to eligible: the unarchive that follows would fail the same way, and failing closed would misreport ordinary threads during a transient error.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/actions/make-mark-not-done-action.test.ts`

## Prior art

_not recorded_
