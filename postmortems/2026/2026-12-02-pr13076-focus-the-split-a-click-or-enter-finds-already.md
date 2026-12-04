---
pr: 13076
title: "fix(previews): focus the split a click or Enter finds already open"
date: 2026-12-02
area: "previews"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/drive-detail-navigation.test.tsx"
  - "apps/web/src/features/drive-view/drive-detail-navigation.tsx"
  - "apps/web/src/features/email-view/email-view-context.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/home/home-view-context.test.tsx"
  - "apps/web/src/features/home/home-view-context.tsx"
  - "apps/web/src/features/tasks-view/route.test.tsx"
  - "apps/web/src/features/tasks-view/tasks-view-context.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(previews): focus the split a click or Enter finds already open

[#13076](https://github.com/macro-inc/macro/pull/13076), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

In Tasks, Drive, Home and Mail, Enter or a click on a row whose item another split already shows says "Content already open" and makes that split active, but keyboard focus stays in the list that was clicked. A list's keys only work while its split is active, so neither split responds until the person clicks into one.

## Fix

The preview guard already handles this for Notifications: an explicit open passes `{ focus: true }`, which brings the other split forward and hands it the keyboard. The same option now goes on each host's explicit opens:

- Tasks: `openTask` passes `{ focus: true }` unless the open is a keyboard step (`keepActive`, from #13052). Every caller is a click, Enter, a sidebar favorite or a time view's open.
- Home: a preview with `activate` (click or Enter) passes `{ focus: true }`; every other preview keeps `keepActive`.
- Drive: `resolveTarget`, which serves Drive's in-list opens and shortcuts, passes `{ focus: true }`.
- Mail: `openThread` passes `{ focus: true }` unless the open is a keyboard step.

Chat needs no change: a click on a conversation another split shows moves it into the rail's split, which keeps the keys.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/drive-view/drive-detail-navigation.test.tsx`
- `apps/web/src/features/email-view/email-view-context.test.tsx`
- `apps/web/src/features/home/home-view-context.test.tsx`
- `apps/web/src/features/tasks-view/route.test.tsx`

## Prior art

_not recorded_
