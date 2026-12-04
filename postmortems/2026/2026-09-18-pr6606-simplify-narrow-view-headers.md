---
pr: 6606
title: "fix(web): simplify narrow view headers"
date: 2026-09-18
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailHeader.tsx"
  - "apps/web/src/features/tasks-view/components/TasksHeader.tsx"
severity: user-facing
source: enriched
---

# fix(web): simplify narrow view headers

[#6606](https://github.com/macro-inc/macro/pull/6606), merged 2026-09-18.

## Symptom

_not recorded_

## Root cause

The narrow email and task headers each built their own dropdown-based controls.

## Fix

`EmailHeader.tsx` and `TasksHeader.tsx` use `SidebarCreateButton` for their narrow headers. The two views share the same create control.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#6482](https://github.com/macro-inc/macro/pull/6482): Adjusted responsive headers in the same views.
