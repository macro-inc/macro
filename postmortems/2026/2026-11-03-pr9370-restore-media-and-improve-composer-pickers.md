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
source: backfilled
---

# fix(gifs): restore media and improve composer pickers

[#9370](https://github.com/macro-inc/macro/pull/9370), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

GIFs selected in the composer were routed through the authenticated image proxy while the image requests omitted credentials. Persisting new selections also removes their dependency on external media URLs. The picker was cramped, could open outside the viewport, and keyboard navigation could move selection outside the visible results.

## Fix

- Load public Klipy GIFs directly with anonymous CORS in the picker, Markdown renderer, and image viewer while preserving proxy routing for other remote images.
- Download selected GIFs without re-encoding, upload through the existing static-file uploader, and insert durable static-file references only after success.
- Enlarge and round the GIF picker, scroll full selection outlines into view, and prevent hover changes from overriding keyboard navigation.
- Focus the larger search field on desktop and mobile without scrolling the page, keep its composer expanded, and isolate picker interactions from composer focus handlers.
- Let explicit GIF picker opens replace active formatting and link menus, and anchor to the editor when the browser caret is missing or has no rendered geometry instead of leaving an active but hidden picker.
- Keep fixed picker positions in viewport coordinates rather than adding page scroll offsets, and recalculate placement when viewport or keyboard space changes.
- Make the mobile slash menu and GIF picker span the available chat width using the mentions menu's side gutters.
- Keep failed uploads retryable, prevent duplicate selections and stale insertions, abort cancelled transfers, and remove unused static files after cancellation or transfer failure.
- Preserve static-file URLs during HTML copying and pasting, alongside animation-byte preservation, caret restoration, cancellation races, and keyboard navigation.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownImage.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/FloatingGifMenu.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/plugins/gif/gifPlugin.test.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/plugins/gif/uploadGif.test.ts`
- `apps/web/src/lib/core/util/imageProxy.test.ts`
- `apps/web/src/lib/core/util/uploadFile.test.ts`

## Prior art

_not recorded_
