---
pr: 6482
title: "fix: new app views responsive ui issues"
date: 2026-09-16
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ViewShell.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/channels-view/components/rail/SlimChannelsRail.tsx"
  - "apps/web/src/features/drive-view/views/drive-layout.tsx"
  - "apps/web/src/features/email-view/components/EmailHeader.tsx"
  - "apps/web/src/features/email-view/components/EmailSidebar.tsx"
  - "apps/web/src/features/tasks-view/components/TasksHeader.tsx"
severity: user-facing
source: enriched
---

# fix: new app views responsive ui issues

[#6482](https://github.com/macro-inc/macro/pull/6482), merged 2026-09-16.

## Symptom

_not recorded_

## Root cause

Several views used separate header and narrow-rail controls.

## Fix

`ViewShell.tsx` adjusts top-bar spacing, and `AgentsView.tsx` and `SlimChannelsRail.tsx` update their header controls. The drive and email views also revise their layout and sidebar controls for narrow widths.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#6426](https://github.com/macro-inc/macro/pull/6426): Changed the shared view headers and sidebar layouts.
