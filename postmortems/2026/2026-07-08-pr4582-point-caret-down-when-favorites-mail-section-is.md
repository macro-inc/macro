---
pr: 4582
title: "fix(sidebar): point caret down when Favorites/Mail section is expanded"
date: 2026-07-08
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/favorites-section.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
severity: user-facing
source: backfilled
---

# fix(sidebar): point caret down when Favorites/Mail section is expanded

[#4582](https://github.com/macro-inc/macro/pull/4582), merged 2026-07-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The sidebar disclosure caret for the Favorites section (and the Mail-accounts link, which shares the identical pattern) renders a single down-pointing `CaretDownIcon` and rotates it 180° whenever `expanded()` is true. Since the icon already points down natively, this flips it to point up exactly while expanded — backwards from the "down = expanded" convention used everywhere else in the app (`Discussion.tsx`, `SplitFileMenu.tsx`, `CollapsibleMessage.tsx`, `BashCodeExecution.tsx`, etc).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
