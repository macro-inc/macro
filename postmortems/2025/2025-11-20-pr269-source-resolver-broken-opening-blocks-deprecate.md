---
pr: 269
title: "fix: source resolver broken opening blocks + deprecate start/html/color blocks"
date: 2025-11-20
area: "repo"
crates: []
paths:
  - "js/app/bun.lock"
  - "js/app/packages/block-color/colorBlockData.ts"
  - "js/app/packages/block-color/component/Block.tsx"
  - "js/app/packages/block-color/component/TopBar.tsx"
  - "js/app/packages/block-color/component/index.ts"
  - "js/app/packages/block-color/definition.ts"
  - "js/app/packages/block-color/package.json"
  - "js/app/packages/block-color/tsconfig.json"
  - "js/app/packages/block-color/type/ColorBlock.ts"
  - "js/app/packages/block-color/util/generateRandomThemeBlock.ts"
  - "js/app/packages/block-color/util/getRandomOklch.ts"
  - "js/app/packages/block-color/util/oklch.ts"
  - "js/app/packages/block-color/util/validateTheme.ts"
  - "js/app/packages/core/block.ts"
  - "js/app/packages/core/component/AI/constant/fileType.ts"
  - "js/app/packages/core/component/EntityIcon.tsx"
  - "js/app/packages/core/component/FileList/constants.tsx"
  - "js/app/packages/core/component/FileList/itemOperations.ts"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/mentions/mentionsPlugin.ts"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/text-paste/textPastePlugin.ts"
  - "js/app/packages/core/constant/allBlocks.ts"
  - "js/app/packages/core/orchestrator.tsx"
  - "js/app/packages/core/signal/preview.ts"
  - "js/app/packages/service-storage/client.ts"
  - "js/app/tsconfig.json"
severity: user-facing
source: backfilled
---

# fix: source resolver broken opening blocks + deprecate start/html/color blocks

[#269](https://github.com/macro-inc/macro/pull/269), merged 2025-11-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

this was caused by click an html document and a) block registry not having html block info despite us having html block defined and b) us not using null check for `syncServiceEnabled`. i remove the html-block references completely as well as deprecated start and color block. the html file will still have its html icon but on click it will convert to code which is acceptable behavior

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
