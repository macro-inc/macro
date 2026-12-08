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
source: enriched
---

# fix(email): mark new mail in an open thread read once it is on screen

[#13300](https://github.com/macro-inc/macro/pull/13300), merged 2026-12-03.

## Symptom

New mail arriving in an already open thread could remain unread even after the reader saw the message.

## Root cause

The email read marker ran on open only, with no visibility-based read for newly arrived email cards.

## Fix

The thread adds arrival read tracking using `MessageReadVisibility`. It marks eligible new mail when visible and respects the mark-on-open setting and an explicit mark-unread action.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-thread/primitives/arrival-reads.test.ts` and `apps/web/src/features/block-email/browser-test/new-mail.browser.e2e.ts` cover visibility-driven marking.

## Prior art

- [#13207](https://github.com/macro-inc/macro/pull/13207): updated how incoming messages appear and stay expanded in an open thread.
