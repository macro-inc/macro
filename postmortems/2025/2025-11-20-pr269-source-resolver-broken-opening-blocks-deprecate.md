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
source: enriched
---

# fix: source resolver broken opening blocks + deprecate start/html/color blocks

[#269](https://github.com/macro-inc/macro/pull/269), merged 2025-11-20.

## Symptom

Clicking an HTML document failed to open its block.

## Root cause

HTML had a block type but no corresponding registry entry. The source resolution path also accessed `syncServiceEnabled` without a null check.

## Fix

The patch removes the obsolete HTML, start, and color block references from the web app. `allBlocks.ts` maps HTML files to the code block, keeping their HTML icon. The source resolution path also guards the `syncServiceEnabled` lookup.

## How it was found

Clicking an HTML document exposed the block-opening failure.

## Prevention

No new regression test added.

## Prior art

None found.
