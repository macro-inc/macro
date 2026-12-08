---
pr: 11565
title: "fix(calendar): show calendar setup above the grid, not over its events"
date: 2026-11-20
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/SetupStatus.test.tsx"
  - "apps/web/src/features/calendar-view/components/SetupStatus.tsx"
  - "apps/web/src/features/calendar-view/components/Workspace.tsx"
  - "apps/web/src/lib/core/component/Toast/ToastRegion.test.tsx"
  - "apps/web/src/lib/core/component/Toast/ToastRegion.tsx"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/toasts.md"
severity: user-facing
source: enriched
---

# fix(calendar): show calendar setup above the grid, not over its events

[#11565](https://github.com/macro-inc/macro/pull/11565), merged 2026-11-20.

## Symptom

A calendar setup pill could cover visible events in the grid, especially when raised above desktop toasts.

## Root cause

The setup UI used an absolute bottom-right pill in the populated grid state.

## Fix

Render the setup prompt in the calendar layout through `SetupBanner` and `Workspace.tsx`. Place it above the grid on desktop and tablet and below on phones, while keeping the overlay for an empty grid.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/features/calendar-view/components/SetupStatus.test.tsx` and the toast region tests for the replacement banner.

## Prior art

- [#11479](https://github.com/macro-inc/macro/pull/11479): It added the inset that raised the previous pill above desktop toasts.
- [#8692](https://github.com/macro-inc/macro/pull/8692): It distinguished setup for the viewer's own inboxes.
