---
pr: 3634
title: "fix(mobile/share): dropdown scope and dismiss fix"
date: 2026-05-28
area: "mobile/share"
crates: []
paths:
  - "js/app/packages/app/component/mobile/MobileDrawer.tsx"
  - "js/app/packages/core/component/TopBar/ShareButton.tsx"
severity: user-facing
source: enriched
---

# fix(mobile/share): dropdown scope and dismiss fix

[#3634](https://github.com/macro-inc/macro/pull/3634), merged 2026-05-28.

## Symptom

_not recorded_

## Root cause

The mobile share drawer lacked a local portal scope. Its share options used a modal
dropdown and the drawer used its default outside-pointer behavior.

## Fix

`js/app/packages/app/component/mobile/MobileDrawer.tsx` marks the drawer content as a
portal scope. `js/app/packages/core/component/TopBar/ShareButton.tsx` uses pointer-down
dismissal for the drawer and makes the share options dropdown nonmodal.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
