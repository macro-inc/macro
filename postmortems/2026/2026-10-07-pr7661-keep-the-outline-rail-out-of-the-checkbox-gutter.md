---
pr: 7661
title: "fix(md): keep the outline rail out of the checkbox gutter"
date: 2026-10-07
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/MarkdownOutline.test.ts"
  - "apps/web/src/features/block-md/component/MarkdownOutline.tsx"
  - "apps/web/src/features/block-md/component/Notebook.tsx"
  - "apps/web/src/lib/core/component/HoverCard.test.tsx"
  - "apps/web/src/lib/core/component/HoverCard.tsx"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: enriched
---

# fix(md): keep the outline rail out of the checkbox gutter

[#7661](https://github.com/macro-inc/macro/pull/7661), merged 2026-10-07.

## Symptom

The Markdown outline rail or its hover preview could intercept clicks on checklist markers.

## Root cause

The rail visibility condition used overall notebook width even when comments pushed the text column into its gutter. The preview also captured pointer events over the column.

## Fix

Measure the actual gutter in `Notebook.tsx` and show the rail only when `outlineFitsGutter` permits it. Use the new pass-through option on `HoverCard` for the heading preview.

## How it was found

Browser hit-testing showed the rail tick or preview element above the checkbox target.

## Prevention

Add gutter threshold cases in `MarkdownOutline.test.ts` and pointer pass-through coverage in `HoverCard.test.tsx`.

## Prior art

None found.
