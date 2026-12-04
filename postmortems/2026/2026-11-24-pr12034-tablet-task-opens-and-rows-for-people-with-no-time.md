---
pr: 12034
title: "fix(time-tracking): tablet task opens and rows for people with no time"
date: 2026-11-24
area: "time-tracking"
crates:
  - "web"
paths:
  - "apps/web/src/features/projects/open-project-task.test.ts"
  - "apps/web/src/features/projects/open-project-task.ts"
  - "apps/web/src/features/projects/project-detail.tsx"
  - "apps/web/src/features/tasks-view/route-views.tsx"
  - "apps/web/src/features/tasks-view/tasks-view.tsx"
  - "apps/web/src/features/tasks-view/time-view.test.ts"
  - "apps/web/src/features/tasks-view/time-view.ts"
  - "apps/web/src/features/time-tracking/components/time-breakdown.tsx"
  - "apps/web/src/features/time-tracking/views/mobile/tasks-time.test.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(time-tracking): tablet task opens and rows for people with no time

[#12034](https://github.com/macro-inc/macro/pull/12034), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **Team on a phone:** a teammate with no time that week was an expandable row reading "0 tasks 0m" that opened to nothing. It is now a plain row with a dash, with no caret and nothing to tap, as the desktop grid shows it.
- **Task opens on a tablet:** a task tapped in My week took over the whole screen, and so did one opened from a project's Time or Tasks tab. Opens now follow the Tasks list's own rule (`useInlinePreviewLayout`, where the pane shows details in place).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/projects/open-project-task.test.ts`
- `apps/web/src/features/tasks-view/time-view.test.ts`
- `apps/web/src/features/time-tracking/views/mobile/tasks-time.test.tsx`

## Prior art

_not recorded_
