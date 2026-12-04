---
pr: 7153
title: "fix(email): give emails bottom clearance above the mobile nav chrome"
date: 2026-10-19
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/views/email-compose.tsx"
  - "apps/web/src/features/email-thread/primitives/scroll-to-message.test.ts"
  - "apps/web/src/features/email-thread/primitives/scroll-to-message.ts"
  - "apps/web/src/features/email-thread/primitives/thread-reply-area.test.ts"
  - "apps/web/src/features/email-thread/primitives/thread-reply-area.ts"
  - "apps/web/src/features/email-thread/views/email-thread.tsx"
  - "apps/web/src/features/email-thread/views/message-list.tsx"
severity: user-facing
source: enriched
---

# fix(email): give emails bottom clearance above the mobile nav chrome

[#7153](https://github.com/macro-inc/macro/pull/7153), merged 2026-10-19.

## Symptom

On mobile, the floating navigation could cover an email's attachments and dragging could fail to reveal them.

## Root cause

`MessageList` padded the content for chrome but used a smaller scroll-padding inset. Focus-driven card scrolling treated a partly covered card as fully visible.

## Fix

The message list sets scroll padding to its bottom inset, and `scroll-to-message.ts` uses the inset when deciding whether a card fits. The mobile compose view also adds bottom clearance.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-thread/primitives/scroll-to-message.test.ts` covers chrome clearance, and `thread-reply-area.test.ts` covers touch reply placement.

## Prior art

None found.
