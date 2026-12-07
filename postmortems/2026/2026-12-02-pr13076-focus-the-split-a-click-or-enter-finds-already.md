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
source: enriched
---

# fix(previews): focus the split a click or Enter finds already open

[#13076](https://github.com/macro-inc/macro/pull/13076), merged 2026-12-02.

## Symptom

Clicking or pressing Enter on a row for an item already open in another split could activate that split while leaving keyboard focus in the list.

## Root cause

The preview selection calls in Tasks, Drive, Home, and Mail omitted the focus option for explicit opens.

## Fix

Pass `{ focus: true }` through each host's explicit preview open. Keep passive keyboard stepping separate so it can leave focus in the list.

## How it was found

_not recorded_

## Prevention

The Drive, email, Home, and Tasks navigation tests check focus options for explicit preview selection.

## Prior art

None found.
