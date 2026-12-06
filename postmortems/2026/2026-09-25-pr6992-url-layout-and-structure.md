---
pr: 6992
title: "fix(settings): url layout and structure"
date: 2026-09-25
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/tests/activity-registration.test.tsx"
  - "apps/web/src/features/auth/EmailAuth.tsx"
  - "apps/web/src/features/settings/Settings.tsx"
  - "apps/web/src/lib/core/constant/SettingsState.test.tsx"
  - "apps/web/src/lib/core/constant/SettingsState.tsx"
  - "apps/web/src/lib/core/constant/settingsSplitUrl.test.ts"
  - "apps/web/src/lib/core/constant/settingsSplitUrl.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(settings): url layout and structure

[#6992](https://github.com/macro-inc/macro/pull/6992), merged 2026-09-25.

## Symptom

_not recorded_

## Root cause

Settings used a helper that embedded the selected tab in the active split URL.

## Fix

`SettingsState.tsx` navigates to `/settings/<tab>` for standalone settings and saves the return URL. `Settings.tsx` resolves the tab from the route, and `EmailAuth.tsx` updates its post-link fallback.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#5167](https://github.com/macro-inc/macro/pull/5167): Preserved URL parameters when opening and closing settings.
