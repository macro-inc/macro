---
pr: 1481
title: "fix(calendar): keep fast phone swipes on the date where they stop"
date: 2026-12-14
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/SnapPager/README.md"
  - "apps/web/src/components/ui/components/SnapPager/SnapPager.test.ts"
  - "apps/web/src/components/ui/components/SnapPager/SnapPager.tsx"
  - "apps/web/src/features/calendar-view/calendar-view.test.tsx"
  - "apps/web/src/features/calendar/components/CalendarPagerContext.test.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): keep fast phone swipes on the date where they stop

[#1481](https://github.com/macro-inc/macro-internal/pull/1481).

## Symptom

A rapid sequence of phone swipes could briefly show an empty viewport and land six weeks beyond the intended week. Reversing direction could cause the same error.

## Root cause

Near the edge of the 41-marker track, a sample one pixel short of the snap point passed the alignment check. The pager moved the origin and wrote the center offset while the compositor was still finishing the original fling. The compositor restored the old offset twice. Each time, a clamp interpreted it as another three pages of travel.

A quick rotation back to the original width exposed a related error. The browser clamped the landscape offset to the last marker while a resize was pending. The pager mistook that offset for a swipe of 60 months.

## Fix

Follow the native offset throughout contact and momentum. Move the seven slots to follow it, even across a large jump. Use 121 stationary touch targets and recenter only when idle. Near the edge, accept a released native scroll end at the exact snap coordinate after another stationary frame. Recognize the old offset if it returns before the next gesture.

Preserve the date through pending resizes, including a return to the starting width.

## How it was found

A touch trace on the development build showed a swipe from week 16 to week 18 ending at week 24. The active grid was 6,048 pixels outside the viewport during the replay. A regression test reproduced both directions on the parent revision.

## Prevention

Tests assert the absence of offset writes through the one-pixel-short sample and replay. They also cover delayed restores, commands at the boundary and 48 pages of travel from nine pages off center. Browser checks compare dates and visible grid positions after repeated flings, rotation and date selection.

## Prior art

- [#1453](2026-12-14-pr1453-paint-the-phone-calendar-before-building-the-grid.md) reduced first-render layout cost with a bounded stationary track.
- [#11964](https://github.com/macro-inc/macro/pull/11964) introduced slot recycling and idle recentering.
- [#9232](2026-10-30-pr9232-stop-ios-channel-scroll-jumping-when-momentum.md) documented ignored scroll writes during native momentum.
- [#12538](2026-12-01-pr12538-correct-loading-navigation-settings-and-layout.md) added the touch clamp that amplified each replay.
- [#12272](2026-11-26-pr12272-page-the-calendar-pager-by-its-fractional-width.md) matched the track to fractional viewport widths.
