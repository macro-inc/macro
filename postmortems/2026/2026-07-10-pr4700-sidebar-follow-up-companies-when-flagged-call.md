---
pr: 4700
title: "fix(sidebar): sidebar follow up - companies when flagged, call controls"
date: 2026-07-10
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/Layout.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): sidebar follow up - companies when flagged, call controls

[#4700](https://github.com/macro-inc/macro/pull/4700), merged 2026-07-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Add a draggable collapsed-sidebar call widget in `Layout.tsx` and clamp its position inside the viewport. Update `app-sidebar/sidebar.tsx` with call controls and the feature-gated Companies entry.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
