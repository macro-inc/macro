---
pr: 4152
title: "fix(settings): make settings sidebar flexible width"
date: 2026-06-17
area: "settings"
crates: []
paths:
  - "js/app/packages/app/component/settings/Settings.tsx"
severity: user-facing
source: enriched
---

# fix(settings): make settings sidebar flexible width

[#4152](https://github.com/macro-inc/macro/pull/4152), merged 2026-06-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`Settings.tsx` sets the settings `SideNav` width to 22% within a range of 168 to 220 pixels. This lets the navigation adjust to the panel width.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
