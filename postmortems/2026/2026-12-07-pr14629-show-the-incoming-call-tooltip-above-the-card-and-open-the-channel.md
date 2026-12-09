---
pr: 14629
title: "fix(calls): show the incoming call tooltip above the card and open the channel without answering"
date: 2026-12-07
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/meetings/components/incoming-call-notification.tsx"
  - "apps/web/src/features/meetings/components/incoming-call-stack.tsx"
  - "apps/web/src/features/meetings/context/incoming-channel-calls.ts"
  - "apps/web/src/features/meetings/incoming-channel-calls.ts"
  - "apps/web/src/features/meetings/views/incoming-call-notifications.tsx"
  - "apps/web/src/features/meetings/views/incoming-channel-call-notification.test.tsx"
  - "apps/web/src/features/meetings/views/incoming-channel-call-notification.tsx"
  - "apps/web/src/index.css"
  - "apps/web/src/lib/i18n/locales/en/calls.ts"
  - "apps/web/src/features/channel/Call/focus-channel-split.ts"
  - "apps/web/src/features/channel/Call/join-channel-call.ts"
  - "apps/web/src/features/channel/Call/open-channel-call-tab.ts"
  - "apps/web/src/features/meetings/components/incoming-call-stack.test.tsx"
severity: user-facing
source: written
---

# fix(calls): show the incoming call tooltip above the card and open the channel without answering

[#14629](https://github.com/macro-inc/macro/pull/14629), merged 2026-12-07.

## Symptom

Hovering a ringing call's card showed a tooltip cut off behind the card. The
card offered only Join and Decline, so opening the call's channel meant
answering first or finding it elsewhere.

## Root cause

The incoming call stack renders in a `z-toast-region` (250) container, while
tooltips portal to the body at `z-tool-tip` (200), so a card's tooltip drew
under the card and the region's padding. The name and detail tooltips were
also always on, repeating visible text.

## Fix

A `z-toast-tooltip` token (260) lifts the card's tooltips above the region;
the name and detail tooltips show only when truncated. The caller details are
now a button that opens the conversation without answering, and the card of
a call opened that way stays in the stack so it can still be joined or
declined.

## How it was found

A user report with a screenshot of the clipped tooltip.

## Prevention

A unit test covers opening without answering. Tooltips on any surface in the
toast region must use `z-toast-tooltip`, noted beside the token in `index.css`.

## Prior art

- https://github.com/macro-inc/macro/pull/11392 introduced the stack, with only Join and Decline.
- https://github.com/macro-inc/macro/pull/4359 set the toast region to 250, above tooltips.
- https://github.com/macro-inc/macro/pull/3399 and https://github.com/macro-inc/macro/pull/13463:
  a floating surface needs its own explicit layer above the surface it must clear.
