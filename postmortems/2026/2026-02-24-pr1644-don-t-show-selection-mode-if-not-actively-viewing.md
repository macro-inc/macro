---
pr: 1644
title: "fix(command): don't show selection mode if not actively viewing list"
date: 2026-02-24
area: "command"
crates: []
paths:
  - "js/app/packages/app/component/command/CommandMenu.tsx"
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
  - "js/app/packages/app/component/split-layout/layoutUtils.ts"
severity: user-facing
source: enriched
---

# fix(command): don't show selection mode if not actively viewing list

[#1644](https://github.com/macro-inc/macro/pull/1644), merged 2026-02-24.

## Symptom

The command menu could stay in entity selection mode after the user switched away from the unified-list split.

## Root cause

The selection in `js/app/packages/app/component/command/CommandMenu.tsx` was not tied to the active split's content.

## Fix

Expose the active split in `layoutManager.ts` and use `createIsActiveSplitContentMemo` in the command menu. Clear the entity action selection when the unified list is no longer active.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
