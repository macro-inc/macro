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
source: enriched
---

# fix(time-tracking): tablet task opens and rows for people with no time

[#12034](https://github.com/macro-inc/macro/pull/12034), merged 2026-11-24.

## Symptom

On phones, people with no time had expandable team rows that opened to nothing. On tablets, opening a task from Time or a project could take over the screen.

## Root cause

The mobile team row always offered expansion, and the affected task open handlers did not consult inline-preview layout.

## Fix

The mobile Time view renders a plain dash row for zero time. `open-project-task.ts` and `tasks-view.tsx` use `useInlinePreviewLayout` to choose an in-place task preview when supported.

## How it was found

_not recorded_

## Prevention

`open-project-task.test.ts`, `time-view.test.ts`, and `time-tracking/views/mobile/tasks-time.test.tsx` cover task placement and zero-time rows.

## Prior art

None found.
