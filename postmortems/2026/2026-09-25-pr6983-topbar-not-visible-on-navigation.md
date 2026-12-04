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
source: backfilled
---

# fix(calendar): topbar not visible on navigation

[#6983](https://github.com/macro-inc/macro/pull/6983), merged 2026-09-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Leaving a new app view was rewriting the next mount as composable and hiding Calendar and Search top bars.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/route.test.tsx`
- `apps/web/src/lib/core/constant/SettingsState.test.tsx`

## Prior art

_not recorded_
