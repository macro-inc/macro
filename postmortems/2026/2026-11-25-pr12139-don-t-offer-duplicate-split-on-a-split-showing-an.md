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
source: backfilled
---

# fix(desktop): don't offer Duplicate split on a split showing an email thread

[#12139](https://github.com/macro-inc/macro/pull/12139), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-36: Duplicate split on a split showing an email thread opens the Email list instead of the thread

## Fix

A thread is an entity, which opens in only one split per tab, so the duplicate's Mail view had the thread refused and fell back to the list. Duplicate split now copies only shells: it is disabled while the split's route claims an entity (any claim outside the `component` namespace views use), which also covers other entities inside shells, such as a CRM record or pipeline board and an agent conversation.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-36/evidence/after.log`: `duplicate-split.test.ts` passes (Mail and Channels lists duplicate, a Mail thread doesn't). Exploration plan AF rerun on this branch's native Linux build (`/home/eric/state/factories/desktop-factory/log/fixes/df-36/evidence/after-planAF`): the thread splits keep `/mail/~/mail/<thread id>` and `/mail/<thread id>` with no list split added, and Tasks still becomes `/mail/~/tasks/~/tasks`.
- **Checks:** `just check`, `bun run type-check`, `bunx vitest run src/components/app/split-layout src/components/view-shell` (39 files, 417 tests)

## Prior art

_not recorded_
