---
pr: 13207
title: "fix(email): keep an open thread steady when new mail arrives"
date: 2026-12-03
area: "email"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/email.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-email/browser-test/new-mail.browser.e2e.ts"
  - "apps/web/src/features/block-email/browser-test/new-mail.html"
  - "apps/web/src/features/block-email/browser-test/new-mail.tsx"
  - "apps/web/src/features/block-email/browser-test/page-keys.tsx"
  - "apps/web/src/features/block-email/browser-test/thread-fixture.tsx"
  - "apps/web/src/features/block-email/component/EmailThreadLoadGate.test.tsx"
  - "apps/web/src/features/block-email/component/EmailThreadLoadGate.tsx"
  - "apps/web/src/features/email-thread/context/email-thread-context.ts"
  - "apps/web/src/features/email-thread/core/thread-stops.test.ts"
  - "apps/web/src/features/email-thread/core/thread-stops.ts"
  - "apps/web/src/features/email-thread/core/thread-window.ts"
  - "apps/web/src/features/email-thread/email-thread.tsx"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.test.ts"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.ts"
  - "apps/web/src/features/email-thread/primitives/new-mail-refresh.test.ts"
  - "apps/web/src/features/email-thread/primitives/new-mail-refresh.ts"
  - "apps/web/src/features/email-thread/primitives/optimistic-send.test.ts"
  - "apps/web/src/features/email-thread/primitives/optimistic-send.ts"
  - "apps/web/src/features/email-thread/primitives/scroll-to-message.test.ts"
  - "apps/web/src/features/email-thread/primitives/scroll-to-message.ts"
  - "apps/web/src/features/email-thread/primitives/thread-navigation.test.ts"
  - "apps/web/src/features/email-thread/primitives/thread-navigation.ts"
  - "apps/web/src/features/email-thread/thread-read-adapter.test.ts"
  - "apps/web/src/features/email-thread/thread-read-adapter.ts"
  - "apps/web/src/features/email-thread/views/message-container.tsx"
  - "apps/web/src/features/email-thread/views/message-list.tsx"
  - "apps/web/src/features/next-soup/actions/make-mark-unread-action.ts"
  - "apps/web/src/features/notifications/components/NotificationReadMarker.tsx"
  - "apps/web/src/features/notifications/mark-row-seen.ts"
  - "apps/web/src/features/notifications/notification-helpers.ts"
  - "apps/web/src/features/notifications/tests/debounced-notification-read-marker.test.tsx"
  - "apps/web/src/features/notifications/tests/row-notification-read.test.ts"
  - "apps/web/src/lib/queries/email/read-state-graphql.test.tsx"
  - "apps/web/src/lib/queries/email/read-state.ts"
  - "apps/web/src/lib/queries/mutation-coverage.test.ts"
  - "apps/web/src/lib/queries/optimistic-resolvers.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-email-read-state.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/email-read-state.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/tests/email-e2e/harness/drafts.ts"
  - "apps/web/tests/email-e2e/harness/list.ts"
  - "apps/web/tests/email-e2e/harness/states-thread.ts"
  - "apps/web/tests/email-e2e/harness/ways-thread-more.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/network.ts"
  - "apps/web/tests/email-e2e/states-thread-toasts.spec.ts"
  - "apps/web/tests/email-e2e/ways-thread-state.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): keep an open thread steady when new mail arrives

[#13207](https://github.com/macro-inc/macro/pull/13207), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Mail looked glitchy when new messages loaded into a thread that was already open. Three things moved under the reader:

- **Opening a thread with new mail reshuffled it.** The cached copy rendered first. About 300 ms later the network answer added the new messages, and the list re-derived its layout from the new length. The message being read folded into the hidden run, the hidden count jumped (3 → 5 in the recordings), and the first new message rendered collapsed. About 0.5 s after opening, the read-on-open mark flipped `is_read`, so the messages that had been expanded because they were unread folded too, and the middle run closed.
- **Mail arriving in an open thread never showed until the thread was reopened.** The thread's `new_email` listener matched notifications on the entity type `email`, but notifications carry `email_thread`, so it never fired.
- **An open reply box closed when new mail landed below it.** The bottom reply belonged to "the last message", and the keyboard went with it. A saved draft kept it open, so this only hit an empty box or text not yet autosaved.

## Fix

The thread view records, for each message, what it was the first time the open thread showed it. The layout decides from that record instead of from the current snapshot.

```
first shown            later snapshots (refetch, read mark, new mail)
a  read      → a…      a…                ← unchanged
b–d read     → hidden  hidden (still 3)  ← hidden run stays on the opened messages, by id
e  read      → e…      e…
f  newest    → f       f                 ← stays expanded after it stops being newest
                       g        → g      ← newer than f: expanded when first shown,
                       h        → h         read or not
```

Read state can't decide the arrivals: opening a thread marks its mail read right away, so when the cached copy is behind, the messages it was missing load already read. Inside the thread they look the same as mail read on another device.

Two things still fold cards. A reply the reader sends from the open thread folds the cards they had seen above it, as before; the thread knows its own sends by the ids the outbox gave them (the draft's, then the server's), so mail the reader sent from another client or address folds nothing. And a revisit: the read mark updated the thread's read state but not its messages', so the cache kept their read flags from earlier reads. The next visit rendered those cached copies as unread, expanded, and folded them when the network answer landed. Marking a thread that reads as unread now asks for its messages' read flags in the mark's own reply.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-email/browser-test/new-mail.browser.e2e.ts`
- `apps/web/src/features/block-email/browser-test/new-mail.html`
- `apps/web/src/features/block-email/browser-test/new-mail.tsx`
- `apps/web/src/features/block-email/browser-test/page-keys.tsx`
- `apps/web/src/features/block-email/browser-test/thread-fixture.tsx`
- `apps/web/src/features/block-email/component/EmailThreadLoadGate.test.tsx`
- `apps/web/src/features/email-thread/core/thread-stops.test.ts`
- `apps/web/src/features/email-thread/primitives/email-thread-state.test.ts`
- `apps/web/src/features/email-thread/primitives/new-mail-refresh.test.ts`
- `apps/web/src/features/email-thread/primitives/optimistic-send.test.ts`
- `apps/web/src/features/email-thread/primitives/scroll-to-message.test.ts`
- `apps/web/src/features/email-thread/primitives/thread-navigation.test.ts`
- `apps/web/src/features/email-thread/thread-read-adapter.test.ts`
- `apps/web/src/features/notifications/tests/debounced-notification-read-marker.test.tsx`
- `apps/web/src/features/notifications/tests/row-notification-read.test.ts`
- `apps/web/src/lib/queries/email/read-state-graphql.test.tsx`
- `apps/web/src/lib/queries/mutation-coverage.test.ts`
- `apps/web/tests/email-e2e/harness/drafts.ts`
- `apps/web/tests/email-e2e/harness/list.ts`
- `apps/web/tests/email-e2e/harness/states-thread.ts`

## Prior art

_not recorded_
