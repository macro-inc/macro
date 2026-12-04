---
pr: 521
title: "fix(tasks): fix task navigation from soup and task split preview, chg(entity): tweak as yet unuses task enity types"
date: 2025-12-09
area: "tasks"
crates: []
paths:
  - "js/app/packages/app/component/Soup.tsx"
  - "js/app/packages/app/component/SoupContext.tsx"
  - "js/app/packages/app/component/ViewConfig.tsx"
  - "js/app/packages/core/component/Properties/utils/suggestedProperties.ts"
  - "js/app/packages/macro-entity/src/types/entity.ts"
severity: user-facing
source: enriched
---

# fix(tasks): fix task navigation from soup and task split preview, chg(entity): tweak as yet unuses task enity types

[#521](https://github.com/macro-inc/macro/pull/521), merged 2025-12-09.

## Symptom

Opening or previewing a task from Soup could display it as a Markdown document.

## Root cause

The split navigation in `SoupContext.tsx` selected a block using only `fileType`. The preview in `Soup.tsx` built the block without task alias context.

## Fix

Resolve the split block type from `subType` when present and pass the task alias with Markdown as its base when creating a task preview. The diff also adds `ExpandedEntityType` for subtype-aware view configuration and adjusts the task and Markdown entity unions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
