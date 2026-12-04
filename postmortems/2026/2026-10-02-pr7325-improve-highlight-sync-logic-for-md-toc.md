---
pr: 7325
title: "fix(md): improve highlight sync logic for md toc"
date: 2026-10-02
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/MarkdownOutline.test.ts"
  - "apps/web/src/features/block-md/component/MarkdownOutline.tsx"
  - "apps/web/src/lib/core/component/HoverCard.test.tsx"
  - "apps/web/src/lib/core/component/HoverCard.tsx"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: enriched
---

# fix(md): improve highlight sync logic for md toc

[#7325](https://github.com/macro-inc/macro/pull/7325), merged 2026-10-02.

## Symptom

The Markdown outline highlighted one heading even when several sections were in view.

## Root cause

`MarkdownOutline.tsx` selected the last heading above a single reference line.

## Fix

Compute all sections overlapping the editor viewport and refresh the highlights on scroll and layout changes. Add section previews and allow their `HoverCard` to stay open during scrolling.

## How it was found

_not recorded_

## Prevention

`MarkdownOutline.test.ts` tests viewport overlap and long sections. `HoverCard.test.tsx` covers the new scroll behavior.

## Prior art

None found.
