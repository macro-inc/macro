---
pr: 13300
title: "fix(email): mark new mail in an open thread read once it is on screen"
date: 2026-12-03
area: "email"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/email.mdx"
  - "apps/web/src/features/block-email/browser-test/new-mail.browser.e2e.ts"
  - "apps/web/src/features/block-email/browser-test/new-mail.tsx"
  - "apps/web/src/features/block-email/browser-test/thread-fixture.tsx"
  - "apps/web/src/features/email-thread/context/email-thread-context.ts"
  - "apps/web/src/features/email-thread/primitives/arrival-reads.test.ts"
  - "apps/web/src/features/email-thread/primitives/arrival-reads.ts"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.ts"
  - "apps/web/src/features/email-thread/tests/fixtures.ts"
  - "apps/web/src/features/email-thread/thread-read-adapter.test.ts"
  - "apps/web/src/features/email-thread/thread-read-adapter.ts"
  - "apps/web/src/features/email-thread/views/message-list.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): mark new mail in an open thread read once it is on screen

[#13300](https://github.com/macro-inc/macro/pull/13300), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Opening an email thread marks it read once, as it opens. Mail that lands while the thread stays open kept its unread mark and its notification, so the reader saw the new message in front of them and still found the thread unread afterwards.

## Fix

An open channel already marks a message that arrives while it is on screen read, with `MessageReadVisibility`. The email thread now does the same, under the same conditions:

```
thread opens ──── EmailReadMarker marks it seen (unchanged)

mail arrives ──── card index >= opened length, unread as it first shows
      │
      ▼
MessageReadVisibility: card intersects the window and the thread's
scroll area, clear of the touch header and floating reply buttons,
tab in the foreground, pane not held by an agent arrival
      │ on screen
      ▼
createArrivalReads.seen()   (one per thread, shared by its cards)
  ├─ this card's arrival came unread, not marked yet → markArrivalSeen():
  │    thread seen, gated by "Mark as read when opened" and the
  │    reader's unread toggle; also writes the thread's notifications
  └─ else, once no arrival waits to be seen: the thread's unseen
       notifications, marked read by entity, re-armed when a late one
       lands or a write settles, max 3 per batch
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-email/browser-test/new-mail.browser.e2e.ts`
- `apps/web/src/features/block-email/browser-test/new-mail.tsx`
- `apps/web/src/features/block-email/browser-test/thread-fixture.tsx`
- `apps/web/src/features/email-thread/primitives/arrival-reads.test.ts`
- `apps/web/src/features/email-thread/tests/fixtures.ts`
- `apps/web/src/features/email-thread/thread-read-adapter.test.ts`

## Prior art

_not recorded_
