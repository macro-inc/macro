---
pr: 12008
title: "fix(desktop): keep the Tasks header's New and Search on screen in a narrow window"
date: 2026-11-24
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/tasks-view/components/TasksControls.tsx"
  - "apps/web/src/features/tasks-view/components/TasksHeader.tsx"
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/runner.ts"
  - "docs/agent-guide/tasks.md"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: enriched
---

# fix(desktop): keep the Tasks header's New and Search on screen in a narrow window

[#12008](https://github.com/macro-inc/macro/pull/12008), merged 2026-11-24.

## Symptom

The Tasks list header could push New, Search, Sort, and Group beyond the pane in a narrow desktop window.

## Root cause

`TasksHeader.tsx` put all actions into one row without using available width to collapse them.

## Fix

The header uses `createLabelCollapse` to hide the layout switch, then Sort and Group, before New or Search overflow. It restores the controls when there is room and disables the sort hotkey while Sort is hidden.

## How it was found

A desktop test run reproduced the overflow in a narrow Tasks pane.

## Prevention

`apps/web/tests/native/runner.ts` adds coverage for Tasks header overflow.

## Prior art

None found.
