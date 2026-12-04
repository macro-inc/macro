---
pr: 13335
title: "fix(email): keep a reply box open on your sent reply while you type"
date: 2026-12-03
area: "email"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/email.mdx"
  - "apps/web/src/features/block-email/browser-test/sent-reply.browser.e2e.ts"
  - "apps/web/src/features/block-email/browser-test/sent-reply.html"
  - "apps/web/src/features/block-email/browser-test/sent-reply.tsx"
  - "apps/web/src/features/block-email/browser-test/thread-fixture.tsx"
  - "apps/web/src/features/email-compose/context/email-form-inputs.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-undo-restoration.test.ts"
  - "apps/web/src/features/email-compose/tests/reply.ts"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.test.ts"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.ts"
  - "apps/web/src/features/email-thread/primitives/thread-navigation.ts"
  - "apps/web/src/features/email-thread/views/message-container.tsx"
  - "apps/web/src/features/email-thread/views/message-list.tsx"
  - "apps/web/src/features/email-thread/views/mobile-email-compose.tsx"
  - "apps/web/src/features/email-thread/views/thread-reply-input.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): keep a reply box open on your sent reply while you type

[#13335](https://github.com/macro-inc/macro/pull/13335), merged 2026-12-03.

## Symptom

A reply box opened on a just-sent message could close, lose its draft, or lose focus during send settlement.

## Root cause

The optimistic and server messages had different IDs, remounting the keyed card and composer. The composer that had already unmounted could still move focus when its send settled.

## Fix

Use a stable card identity and map it to the server reply target for draft and send operations. Prevent an unmounted reply composer from taking focus from the current one.

## How it was found

_not recorded_

## Prevention

Updated identity cases in `email-thread/primitives/email-thread-state.test.ts` and draft undo coverage in `reply-undo-restoration.test.ts`.

## Prior art

None found.
