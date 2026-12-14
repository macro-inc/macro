---
pr: 1453
title: "fix(calendar): paint the phone calendar before building the grid"
date: 2026-12-14
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/SnapPager/README.md"
  - "apps/web/src/components/ui/components/SnapPager/SnapPager.test.ts"
  - "apps/web/src/components/ui/components/SnapPager/SnapPager.tsx"
  - "apps/web/src/components/ui/components/SnapPager/snap-pager.css"
  - "apps/web/src/features/calendar-view/calendar-navigation.test.ts"
  - "apps/web/src/features/calendar-view/calendar-opening.ts"
  - "apps/web/src/features/calendar-view/calendar-view-skeleton.tsx"
  - "apps/web/src/features/calendar-view/components/Page.tsx"
  - "apps/web/src/features/calendar-view/components/Workspace.tsx"
  - "apps/web/src/features/calendar-view/route-views.tsx"
  - "apps/web/src/features/calendar/components/CalendarGridSkeleton.tsx"
  - "apps/web/src/features/calendar/components/CalendarPagerContext.test.tsx"
  - "apps/web/src/features/calendar/components/agenda/AgendaSkeleton.tsx"
  - "apps/web/src/observability/launch-checkpoint.test.ts"
  - "apps/web/src/observability/launch-checkpoint.ts"
  - "apps/web/src/observability/native-lifecycle.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): paint the phone calendar before building the grid

[#1453](https://github.com/macro-inc/macro-internal/pull/1453).

## Symptom

Opening Calendar soon after launch could leave the phone unresponsive before the first week requested its events. Some launches ended with the route matched and no mount recorded.

## Root cause

The first page built a 2,001-target native snap track and measured it repeatedly as the grid mounted. In a cold touch trace, geometry reads accounted for 824 of 1,851 samples. The route skeleton could disappear while still transparent. The reproduction showed a second of blocking work, short of the longest reported gaps.

## Fix

Use 41 stationary targets on touch. Recenter at idle or on an aligned page near the edge during continuous motion. Moving the markers themselves caused the browser to snap to a different date. Paint the skeleton immediately, then build the shell, visible page and grid on separate frames.

## How it was found

A cold load and a dock tap against a synthetic native cache isolated layout before the first read. Changing only the marker count reduced the first geometry read from 202 ms to 28 ms.

## Prevention

Pager tests pin both track sizes, active dates and recentering in either direction. Opening tests cover paint boundaries, cancellation and native-only phases. A one-second native mobile probe records stalls that the previous 15-second heartbeat missed.

## Prior art

- [#405](2026-12-09-pr405-keep-the-phone-calendar-responsive-while-the-cache-starts.md) limited initial work to the visible week while the cache starts.
- [#873](https://github.com/macro-inc/macro-internal/pull/873) saved the last launch phase and added a slow heartbeat.
- [#14420](https://github.com/macro-inc/macro/pull/14420) and [#14435](https://github.com/macro-inc/macro/pull/14435) staged the surrounding grids and reset staging on view changes.
- [#14830](https://github.com/macro-inc/macro/pull/14830) preserved the workspace across period changes.
- [#10465](https://github.com/macro-inc/macro/pull/10465) preloaded the phone view to avoid showing a loading skeleton.
