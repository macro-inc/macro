---
pr: 8946
title: "fix(calendar): open a bare calendar path at the preferred period"
date: 2026-10-28
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/split-router/legacy-route.test.ts"
  - "apps/web/src/components/app/split-layout/split-router/legacy-route.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(calendar): open a bare calendar path at the preferred period

[#8946](https://github.com/macro-inc/macro/pull/8946), merged 2026-10-28.

## Symptom

Opening a bare Calendar URL sent a signed-in user to Home.

## Root cause

The split route required a period, so the bare path reached the not-found route and then the app fallback.

## Fix

Handle the bare `calendar` segment in `handleLegacySplitPath` and use `getPreferredCalendarPeriodView()` to build the pane route. Preserve the event query target.

## How it was found

_not recorded_

## Prevention

`legacy-route.test.ts` covers the preferred period and event target through the route upgrade.

## Prior art

None found.
