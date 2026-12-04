---
pr: 9407
title: "fix(tags): preserve picker drafts across live updates"
date: 2026-11-03
area: "tags"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/tags/EntityRowTags.tsx"
  - "apps/web/src/features/property/tags/tag-picker-session.ts"
  - "apps/web/src/features/property/tags/tag-sets-context.test.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(tags): preserve picker drafts across live updates

[#9407](https://github.com/macro-inc/macro/pull/9407), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

Live tag refreshes can erase staged selections or unmount an open picker
when a sorted insertion moves its chip beyond the visible limit.

## Fix

- Reconcile remote tag updates with staged additions and removals, keeping
  draft intent intact if an optimistic tag deletion rolls back.
- Keep the active chip within the visible limit until the picker closes,
  while retaining cleanup when the chip is deleted.
- Cover live updates, sorted insertions, and deletion rollback with
  regression tests, and update property and task editing guidance.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/tags/tag-sets-context.test.tsx`

## Prior art

_not recorded_
