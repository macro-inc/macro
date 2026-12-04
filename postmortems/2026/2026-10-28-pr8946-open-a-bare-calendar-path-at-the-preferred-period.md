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
source: backfilled
---

# fix(calendar): open a bare calendar path at the preferred period

[#8946](https://github.com/macro-inc/macro/pull/8946), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Opening `/app/calendar` lands on Home. Every Calendar route carries a period, so the bare path matches only the not-found route. The router then falls back to the base route, which sends a signed-in user to Home.

## Fix

- `handleLegacySplitPath` turns a bare `calendar` path into the Calendar pane at `getPreferredCalendarPeriodView()`, as it already does for `documents`, `files`, and `getting-started`. The router writes the period URL back and keeps an `eventId`. Phones and the desktop app's hash URLs go through the same path upgrade.
- Rejected an optional period in the `calendar/:period` route, which would put a local storage read inside route matching.
- Add a router test that opens app URLs through the real path upgrade and app middleware over the Calendar, Home, and base routes.
- List the bare path in the navigation agent guide.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/split-router/legacy-route.test.ts`

## Prior art

_not recorded_
