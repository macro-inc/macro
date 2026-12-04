---
pr: 3825
title: "fix(ai): mentions flashing in chat stream"
date: 2026-06-08
area: "ai"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
  - "js/app/packages/queries/preview/index.ts"
  - "js/app/packages/queries/preview/preview.ts"
severity: user-facing
source: enriched
---

# fix(ai): mentions flashing in chat stream

[#3825](https://github.com/macro-inc/macro/pull/3825), merged 2026-06-08.

## Symptom

Mentions could flash while a chat response streamed.

## Root cause

`LazyDecorator` in `StaticMarkdown.tsx` did not use cached item previews when deciding how to render mentions.

## Fix

`StaticMarkdown.tsx` consults cached preview data during lazy rendering. `queries/preview/preview.ts` exposes `getCachedItemPreview` for that lookup.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
