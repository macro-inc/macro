---
pr: 7835
title: "fix(md): restore md embed card behavior and improve menu options"
date: 2026-10-09
area: "md"
crates:
  - "graphics"
  - "web"
paths:
  - "apps/web/src/features/block-canvas/canvas-next/README.md"
  - "apps/web/src/features/block-canvas/canvas-next/canvas-next-document.tsx"
  - "apps/web/src/features/block-canvas/canvas-next/canvas-next.tsx"
  - "apps/web/src/features/block-canvas/canvas-next/views/canvas-read-only-view.tsx"
  - "apps/web/src/features/block-canvas/canvas-next/views/canvas-toolbars.tsx"
  - "apps/web/src/features/block-canvas/component/Block.tsx"
  - "apps/web/src/features/block-md/context/markdown-document-context.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentCard.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentCard.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/restore-focus/restoreFocusPlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/restore-focus/restoreFocusPlugin.ts"
  - "docs/AGENT_GUIDE/documents.md"
  - "packages/graphics/src/browser/index.ts"
  - "packages/graphics/src/solid/index.tsx"
  - "packages/graphics/tests/read-only-input.test.ts"
severity: user-facing
source: enriched
---

# fix(md): restore md embed card behavior and improve menu options

[#7835](https://github.com/macro-inc/macro/pull/7835), merged 2026-10-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Restore Markdown canvas embeds as read-only surfaces with Select and Hand tools. The canvas embed passes `isEmbedded` and suppresses editing and transform handles.

## How it was found

_not recorded_

## Prevention

Updated embed and focus coverage in `DocumentCard.test.tsx` and `restoreFocusPlugin.test.ts`, and read-only input tests in `packages/graphics/tests/read-only-input.test.ts`.

## Prior art

None found.
