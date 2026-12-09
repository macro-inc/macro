---
pr: 9370
title: "fix(gifs): restore media and improve composer pickers"
date: 2026-11-03
area: "gifs"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownImage.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownImage.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/ActionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/FloatingGifMenu.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/FloatingGifMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/directive/floatWithSelection.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/gif/gifPlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/gif/gifPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/gif/uploadGif.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/gif/uploadGif.ts"
  - "apps/web/src/lib/core/component/Lightbox/Lightbox.tsx"
  - "apps/web/src/lib/core/util/imageProxy.test.ts"
  - "apps/web/src/lib/core/util/imageProxy.ts"
  - "apps/web/src/lib/core/util/uploadFile.test.ts"
  - "apps/web/src/lib/core/util/uploadFile.ts"
  - "apps/web/src/lib/service-clients/service-static-files/client.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(gifs): restore media and improve composer pickers

[#9370](https://github.com/macro-inc/macro/pull/9370), merged 2026-11-03.

## Symptom

Composer GIFs could fail to load, and the picker could appear outside the viewport or move keyboard selection out of sight.

## Root cause

Public GIF URLs passed through an authenticated proxy without credentials. Picker positioning and scroll behavior could lose the visible anchor or selected row.

## Fix

`imageProxy.ts` permits direct loading for public GIF media, and the GIF plugin uploads selected media before inserting a static-file reference. `FloatingGifMenu.tsx` and the floating selection helpers manage the viewport anchor, focus, and selected-row scrolling.

## How it was found

_not recorded_

## Prevention

The changes add or update GIF upload, proxy, and picker tests including `apps/web/src/lib/core/component/LexicalMarkdown/plugins/gif/uploadGif.test.ts` and `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/FloatingGifMenu.test.tsx`.

## Prior art

- [#8813](https://github.com/macro-inc/macro/pull/8813): Earlier mobile GIF picker visibility fix.
