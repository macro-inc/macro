---
pr: 4787
title: "fix(ios): mobile touch menus"
date: 2026-07-13
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/MobileDock.tsx"
  - "apps/web/src/components/app/mobile/MobileTouchMenu.tsx"
  - "apps/web/src/components/app/mobile/PillTabs.tsx"
  - "apps/web/src/features/command/mobile/MobileSearch.tsx"
severity: user-facing
source: enriched
---

# fix(ios): mobile touch menus

[#4787](https://github.com/macro-inc/macro/pull/4787), merged 2026-07-13.

## Symptom

Tapping mobile tabs or opening their overflow menu could move focus away from the active input.

## Root cause

`PillTabs` prevented pointer focus only when a caller set `preserveFocus`. Its overflow trigger also maintained separate pointer and click behavior.

## Fix

`apps/web/src/components/app/mobile/PillTabs.tsx` prevents pointer focus on all tabs and uses the shared trigger. `MobileTouchMenu.tsx` prevents default pointer-down behavior and opens from that event.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
