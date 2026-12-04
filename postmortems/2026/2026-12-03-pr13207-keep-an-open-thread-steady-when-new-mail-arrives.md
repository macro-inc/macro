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
source: enriched
---

# fix(email): keep an open thread steady when new mail arrives

[#13207](https://github.com/macro-inc/macro/pull/13207), merged 2026-12-03.

## Symptom

A thread refresh could fold the message the reader was viewing, change the hidden count, or leave freshly received mail collapsed. Marking the thread read on open could fold unread cards again.

## Root cause

Thread layout and expansion were re-derived from the changing message count and read flags while the same thread was mounted.

## Fix

The thread state preserves its opening expansion choices and brings arriving messages into the open thread without rearranging already rendered cards. The reply composer keeps its text and focus through refreshes.

## How it was found

Screen recordings showed the hidden-message count and card expansion changing during the first live refresh.

## Prevention

`apps/web/src/features/block-email/browser-test/new-mail.browser.e2e.ts` covers a new arrival during compose, and `apps/web/src/features/email-thread/primitives/new-mail-refresh.test.ts` covers thread refresh state.

## Prior art

None found.
