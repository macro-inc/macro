---
pr: 8405
title: "fix(calendar): use dropdown for month picker on desktop"
date: 2026-10-21
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/MonthDrawer.tsx"
severity: user-facing
source: backfilled
---

# fix(calendar): use dropdown for month picker on desktop

[#8405](https://github.com/macro-inc/macro/pull/8405), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

The calendar month picker was showing a mobile-style bottom drawer on desktop browsers. This happened because `MonthDrawer` always rendered `MobileDrawer` regardless of device type, causing an awkward mobile UI to appear on desktop when the split header layout was used.

## Fix

- Modified `MonthDrawer` in `apps/web/src/features/calendar/components/MonthDrawer.tsx` to conditionally render:
  - **Touch devices:** Keep the existing `MobileDrawer` with `radio-group` presentation
  - **Desktop:** Use `Dropdown` with standard menu presentation
- Extracted trigger content into a shared helper to avoid duplication
- Updated component docstring to reflect the new behavior

The `CalendarMonthMenu` already supported both presentations (`menu` and `radio-group`), so the fix only required switching the container component based on `isTouchDevice()`.

[Month picker dropdown on desktop](https://cursor.com/agents/bc-5caee332-d951-4c38-a403-770ab34beb31/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fscreenshots%2Fmonth-picker-dropdown.webp)

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-5caee332-d951-4c38-a403-770ab34beb31?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-5caee332-d951-4c38-a403-770ab34beb31&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
