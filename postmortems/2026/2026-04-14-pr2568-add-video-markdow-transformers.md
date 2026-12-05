---
pr: 2568
title: "fix(md): add video markdow transformers"
date: 2026-04-14
area: "md"
crates: []
paths:
  - "js/app/packages/block-md/component/ComposeTask.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/MarkdownImage.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/MarkdownVideo.tsx"
  - "js/app/packages/lexical-core/transformers/index.ts"
  - "js/app/packages/lexical-core/transformers/video.ts"
severity: user-facing
source: enriched
---

# fix(md): add video markdow transformers

[#2568](https://github.com/macro-inc/macro/pull/2568), merged 2026-04-14.

## Symptom

Markdown video nodes lacked a transformer for their internal representation.

## Root cause

The transformer registry in `lexical-core/transformers/index.ts` did not include a video transformer.

## Fix

Add and register `I_VIDEO` in `lexical-core/transformers/video.ts` to convert the internal video representation. Update the video and image decorator styles and enable selection data in `ComposeTask.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
