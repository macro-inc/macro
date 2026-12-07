---
pr: 7953
title: "fix(settings): always show the Notifications tab on every platform"
date: 2026-10-13
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/Account.tsx"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "apps/web/src/lib/core/constant/settingsTabsAvailability.test.ts"
  - "apps/web/src/lib/core/constant/settingsTabsConfig.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(settings): always show the Notifications tab on every platform

[#7953](https://github.com/macro-inc/macro/pull/7953), merged 2026-10-13.

## Symptom

Desktop Settings could omit Notifications and show its switch under Account while the web app showed a dedicated tab.

## Root cause

Tab availability depended on the remote `enableNotificationSettings` flag, with Account rendering the legacy toggle when it was off.

## Fix

Make Notifications a platform-independent tab in `settingsTabsConfig.tsx`. Remove the rollout flag and the legacy Account row.

## How it was found

A user report identified the desktop and web settings mismatch.

## Prevention

Add a flag-off availability test for all platforms in `apps/web/src/lib/core/constant/settingsTabsAvailability.test.ts`.

## Prior art

None found.
