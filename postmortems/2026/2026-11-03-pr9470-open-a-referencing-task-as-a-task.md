---
pr: 9470
title: "fix(references): open a referencing task as a task"
date: 2026-11-03
area: "references"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/References.test.tsx"
  - "apps/web/src/lib/core/component/References.tsx"
severity: user-facing
source: enriched
---

# fix(references): open a referencing task as a task

[#9470](https://github.com/macro-inc/macro/pull/9470), merged 2026-11-03.

## Symptom

Opening a referencing task from References could open it as a Markdown document.

## Root cause

The row in `References.tsx` selected the block from file type without considering document subtype.

## Fix

Use `itemToBlockName` in `apps/web/src/lib/core/component/References.tsx`. The helper honors task and other document subtypes.

## How it was found

_not recorded_

## Prevention

Test task and plain document navigation in `apps/web/src/lib/core/component/References.test.tsx`.

## Prior art

None found.
