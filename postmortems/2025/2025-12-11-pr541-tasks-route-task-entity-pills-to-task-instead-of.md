---
pr: 541
title: "fix [tasks] - route task entity pills to task instead of md"
date: 2025-12-11
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/component/Properties/hooks/usePropertyEntityDisplay.tsx"
severity: user-facing
source: enriched
---

# fix [tasks] - route task entity pills to task instead of md

[#541](https://github.com/macro-inc/macro/pull/541), merged 2025-12-11.

## Symptom

Clicking a task entity pill opened the Markdown view for the task.

## Root cause

`usePropertyEntityDisplay` let task-typed entities and document previews with subtype `task` fall through to generic document routing.

## Fix

In `usePropertyEntityDisplay.tsx`, return the `task` route for explicit `TASK` types. Use the same route for document previews whose `subType` is `task`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
