---
pr: 11707
title: "fix(channels): wrap long sender names in the gutter notification list"
date: 2026-11-23
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel-notification-stacks/AGENTS.md"
  - "apps/web/src/features/channel-notification-stacks/browser-test/gutter.browser.e2e.ts"
  - "apps/web/src/features/channel-notification-stacks/browser-test/gutter.tsx"
  - "apps/web/src/features/channel-notification-stacks/components/stack-list.tsx"
  - "apps/web/src/features/channel-notification-stacks/views/notification-list.tsx"
severity: user-facing
source: backfilled
---

# fix(channels): wrap long sender names in the gutter notification list

[#11707](https://github.com/macro-inc/macro/pull/11707), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

In the channel gutter's notification list (behind `enable-channel-notification-gutter`), a row whose label held a long email address was cut off at the card's right edge, with no wrap and no ellipsis. The label had no `overflow-wrap`, so the address stayed one unbreakable token wider than the row. The list's `overflow-y-auto` scroller also scrolls horizontally, so it cut the token off. This happened both in the docked card and in the popover.

Task: https://macro.com/app/task/01a1fb39-ff93-7abf-b35a-de9c1fa066ca

## Fix

- `components/stack-list.tsx`: the row label uses `wrap-anywhere` (alone, per the web guide) and `line-clamp-2`, so long names and addresses wrap inside the row and end in an ellipsis after two lines. The row button is now the trigger of an `@ui` `Tooltip`. The tooltip shows the full label only when the clamp hides part of it, measured when the pointer or focus arrives. The unread dot, the kind icon and the trailing check keep their places on the first line.
- `browser-test/`: the fixture's `?names=long` gives senders long synthetic addresses and a long multi-word name. New regressions check the docked card and the popover. On every row, its button, its label, the surface and the scroller, they check that nothing overflows sideways (`scrollWidth ≤ clientWidth`), that labels stay within two lines and inside the surface, and that the lead icon lines up with the first line. They also check that the check stays inside the surface, that a clamped label shows its full text in a tooltip, and that a label that fits shows none.
- Feature `AGENTS.md`: documents the wrap/clamp rule and the `names=long` fixture flag.

Tabbing to a clamped row in the popover now opens its tooltip, so Escape closes the tooltip first, as it already does on the row's check button.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel-notification-stacks/browser-test/gutter.browser.e2e.ts`
- `apps/web/src/features/channel-notification-stacks/browser-test/gutter.tsx`

## Prior art

_not recorded_
