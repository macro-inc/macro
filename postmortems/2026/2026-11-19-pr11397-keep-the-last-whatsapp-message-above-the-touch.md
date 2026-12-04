---
pr: 11397
title: "fix(external-chat): keep the last WhatsApp message above the touch composer"
date: 2026-11-19
area: "external-chat"
crates:
  - "web"
paths:
  - "apps/web/src/features/external-chat/AGENTS.md"
  - "apps/web/src/features/external-chat/views/external-chat-view.tsx"
  - "apps/web/tests/functional/whatsapp-linked.spec.ts"
severity: user-facing
source: backfilled
---

# fix(external-chat): keep the last WhatsApp message above the touch composer

[#11397](https://github.com/macro-inc/macro/pull/11397), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

On touch devices the WhatsApp chat's composer floats in the bottom chrome
(`FloatRegionOrInline`, which floats on every touch device). The timeline only
reserved the chrome's height on phones (`mobile:pb-(--mobile-content-inset-bottom)`),
so on tablets, and on Android phones wider than 640px, the newest messages sat
under the composer and dock. On every touch device, a draft that grew to
several lines also covered the newest messages: the timeline re-pinned to the
bottom only when its content changed size, not when its padding changed.

Task: https://macro.com/app/task/01a1f03d-13af-7d61-bd2d-a9b16b00e367

## Fix

- `external-chat-view.tsx`: the timeline pads `--mobile-content-inset-bottom`
  under `touch:`, as the channel thread list and the other touch lists do. That
  variable is the float host's height, and it already includes the dock and the
  bottom safe area on iOS, Android and the mobile web.
- The existing `ResizeObserver` now also observes the scroller, so a reader
  following the bottom stays there when its viewport changes: a growing draft
  on touch, or the inline composer or window on desktop. Readers scrolled up
  are left where they are, as before.
- `whatsapp-linked.spec.ts`: a phone (390px) and tablet (820px) touch test
  checks that the last message clears the floating composer on open, and still
  clears it after a four-line draft raises the composer.
- `features/external-chat/AGENTS.md`: documents the inset and the observer.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/tests/functional/whatsapp-linked.spec.ts`

## Prior art

_not recorded_
