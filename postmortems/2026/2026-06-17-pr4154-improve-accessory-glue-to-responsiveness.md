---
pr: 4154
title: "fix(md): improve accessory glue to responsiveness"
date: 2026-06-17
area: "md"
crates: []
paths:
  - "js/app/packages/channel/Message/ChannelMessage.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/accessory/CodeBoxAccessory.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/directive/glueToElement.ts"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/node-accessory/nodeAccessoryPlugin.ts"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/shared/utils.ts"
  - "js/app/packages/core/component/LexicalMarkdown/styles.css"
severity: user-facing
source: enriched
---

# fix(md): improve accessory glue to responsiveness

[#4154](https://github.com/macro-inc/macro/pull/4154), merged 2026-06-17.

## Symptom

_not recorded_

## Root cause

`glueToElement.ts` positioned the floating accessory relative to the editor root, which could differ from its CSS offset parent. It did not schedule updates on editor mutations.

## Fix

`glueToElement` measures offsets relative to the accessory's mount element and batches repositioning on editor mutations. `plugins/shared/utils.ts` shares the mutation observer per editor, and `StaticMarkdown.tsx` adds placeholders for blank code lines.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1428](https://github.com/macro-inc/macro/pull/1428): Earlier fix for positioning nested Markdown node accessories.
