---
pr: 12139
title: "fix(desktop): don't offer Duplicate split on a split showing an email thread"
date: 2026-11-25
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitHeaderContextMenu.tsx"
  - "apps/web/src/components/app/split-layout/tests/duplicate-split.test.ts"
  - "apps/web/src/components/app/split-layout/tests/fixtures.ts"
  - "apps/web/src/components/app/split-layout/utils/canDuplicateSplit.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(desktop): don't offer Duplicate split on a split showing an email thread

[#12139](https://github.com/macro-inc/macro/pull/12139), merged 2026-11-25.

## Symptom

Duplicate split on a Mail split showing an email opened the list instead of a second copy of the thread.

## Root cause

`SplitHeaderContextMenu.tsx` checked only that the split contained a component shell. It ignored the entity claim inside that shell, which prevents a second instance of the thread.

## Fix

`canDuplicateSplit.ts` checks the route claim before offering duplication. The menu allows duplicate shells only when they are not showing a claimed entity.

## How it was found

A desktop reproduction duplicated a split with an open email thread and got the list in the new split.

## Prevention

`apps/web/src/components/app/split-layout/tests/duplicate-split.test.ts` covers route-claim handling.

## Prior art

None found.
