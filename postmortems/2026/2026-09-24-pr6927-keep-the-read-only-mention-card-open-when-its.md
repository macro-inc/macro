---
pr: 6927
title: "fix(calendar): keep the read-only mention card open when its chip is clicked"
date: 2026-09-24
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/HoverCard.test.tsx"
  - "apps/web/src/lib/core/component/HoverCard.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
severity: user-facing
source: backfilled
---

# fix(calendar): keep the read-only mention card open when its chip is clicked

[#6927](https://github.com/macro-inc/macro/pull/6927), merged 2026-09-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Clicking a calendar mention chip for a meeting that is on none of your calendars made its preview card flash. The pointer-down landed on the trigger, outside the card content, so Kobalte's dismissable layer closed the card, and then the click's read-only branch reopened it. `HoverCard` now takes an opt-in `keepOpenOnTriggerPress` that cancels that outside-pointer-down dismissal when the target is the card's own trigger, and `DocumentMention` sets it only for read-only calendar mentions. Other hover cards, and calendar mentions that open your copy of the meeting, still dismiss on press. Keyboard Enter on a selected chip still opens the card.

Kobalte forwards `onPointerDownOutside` to the hover-card content's `DismissableLayer` but leaves it out of the content types, so it is passed through a spread. The new `HoverCard.test.tsx` runs against real Kobalte and fails if that passthrough ever stops working.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/HoverCard.test.tsx`

## Prior art

_not recorded_
