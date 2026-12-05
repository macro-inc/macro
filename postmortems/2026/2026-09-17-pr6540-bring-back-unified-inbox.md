---
pr: 6540
title: "fix(mobile): bring back unified inbox"
date: 2026-09-17
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/app-sidebar/sidebar.tsx"
  - "apps/web/src/components/app/mobile/mobile-dock-views.ts"
  - "apps/web/src/components/app/split-layout/componentRegistry.tsx"
  - "docs/AGENT_GUIDE/navigation.md"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(mobile): bring back unified inbox

[#6540](https://github.com/macro-inc/macro/pull/6540), merged 2026-09-17.

## Symptom

Mobile navigation showed Home where the unified Notifications view was expected.

## Root cause

The inbox entry and shared route did not select the original Notifications view for touch devices.

## Fix

Use a Notifications label and bell icon in the mobile dock and touch sidebar. Route touch devices to the original Notifications soup view through `componentRegistry.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
