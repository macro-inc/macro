---
pr: 10881
title: "fix(calendar): toggle single calendars in the phone settings sheet"
date: 2026-11-16
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/CalendarSettingsDropdown.tsx"
  - "apps/web/src/features/calendar/components/SourceControls.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): toggle single calendars in the phone settings sheet

[#10881](https://github.com/macro-inc/macro/pull/10881), merged 2026-11-16.

## Symptom

The phone calendar settings sheet could toggle a whole account but offered no individual calendar controls.

## Root cause

`CalendarSettingsDropdown.tsx` presented account-level controls while the per-calendar sidebar was absent on mobile.

## Fix

Add expandable accounts with individual calendar controls in the phone sheet. Keep the account-level control for toggling every calendar.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
