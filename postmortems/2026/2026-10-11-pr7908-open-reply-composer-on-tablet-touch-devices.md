---
pr: 7908
title: "fix(email): open reply composer on tablet touch devices"
date: 2026-10-11
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/context/email-thread-context.ts"
  - "apps/web/src/features/email-thread/email-thread.tsx"
  - "apps/web/src/features/email-thread/primitives/reply-actions.test.ts"
  - "apps/web/src/features/email-thread/primitives/reply-actions.ts"
  - "apps/web/src/features/email-thread/primitives/thread-navigation.ts"
  - "apps/web/src/features/email-thread/tests/fixtures.ts"
  - "apps/web/src/features/email-thread/views/bottom-reply-buttons.tsx"
  - "apps/web/src/features/email-thread/views/message-container.tsx"
severity: user-facing
source: enriched
---

# fix(email): open reply composer on tablet touch devices

[#7908](https://github.com/macro-inc/macro/pull/7908), merged 2026-10-11.

## Symptom

Tapping Reply or Forward in an email thread on a tablet did not open a composer.

## Root cause

`openEmailReplyComposerForMessage` checked `isMobile`, which requires phone-width layout, but the inline composer was hidden for all touch devices.

## Fix

`email-thread/primitives/reply-actions.ts` selects the drawer using `isTouch`. Reply buttons and thread hotkeys pass the shared touch state.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-thread/primitives/reply-actions.test.ts` covers the touch drawer and non-touch inline path.

## Prior art

None found.
