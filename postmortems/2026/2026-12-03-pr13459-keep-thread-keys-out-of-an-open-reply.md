---
pr: 13459
title: "fix(email): keep thread keys out of an open reply"
date: 2026-12-03
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-email/browser-test/reply-keys.browser.e2e.ts"
  - "apps/web/src/features/block-email/browser-test/reply-keys.html"
  - "apps/web/src/features/block-email/browser-test/reply-keys.tsx"
  - "apps/web/src/features/block-email/browser-test/thread-fixture.tsx"
  - "apps/web/src/features/email-compose/primitives/reply-composer-focus.test.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer-focus.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/features/email-thread/core/thread-keyboard.ts"
  - "apps/web/src/features/email-thread/core/thread-stops.test.ts"
  - "apps/web/src/features/email-thread/core/thread-stops.ts"
  - "apps/web/src/features/email-thread/primitives/thread-navigation.test.ts"
  - "apps/web/src/features/email-thread/primitives/thread-navigation.ts"
  - "apps/web/src/features/email-thread/views/thread-reply-input.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): keep thread keys out of an open reply

[#13459](https://github.com/macro-inc/macro/pull/13459), merged 2026-12-03.

## Symptom

Escape in an email reply could leave focus on the page body. N and P could focus the reply and send subsequent keystrokes into the draft.

## Root cause

The editor's Escape handler blurred the input without restoring thread focus, and thread navigation included the open reply among message stops.

## Fix

Handle unclaimed Escape after the editor update and use a common exit path that clears the caret and cancels queued focus. Keep open replies out of N, P, and command-menu navigation.

## How it was found

_not recorded_

## Prevention

Cover reply exits and navigation in `reply-composer-focus.test.ts`, `thread-stops.test.ts`, and `apps/web/src/features/block-email/browser-test/reply-keys.browser.e2e.ts`.

## Prior art

None found.
