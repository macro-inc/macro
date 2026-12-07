---
pr: 6983
title: "fix(calendar): topbar not visible on navigation"
date: 2026-09-25
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/componentRegistry.tsx"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/split-router/app-route-shell.tsx"
  - "apps/web/src/features/agents-view/route.test.tsx"
  - "apps/web/src/features/agents-view/route.tsx"
  - "apps/web/src/features/companies/route.tsx"
  - "apps/web/src/lib/core/constant/SettingsState.test.tsx"
  - "apps/web/src/lib/core/constant/SettingsState.tsx"
severity: user-facing
source: enriched
---

# fix(calendar): topbar not visible on navigation

[#6983](https://github.com/macro-inc/macro/pull/6983), merged 2026-09-25.

## Symptom

Calendar and Search could open without a top bar after leaving a new app view.

## Root cause

The old view could leave composable-header metadata on the next mount.

## Fix

Resolve initial component metadata in `apps/web/src/components/app/split-layout/componentRegistry.tsx` for the view being mounted. Use that metadata in split navigation so the new route gets its own header behavior.

## How it was found

_not recorded_

## Prevention

Update route and settings state tests in `apps/web/src/features/agents-view/route.test.tsx` and `apps/web/src/lib/core/constant/SettingsState.test.tsx`.

## Prior art

None found.
