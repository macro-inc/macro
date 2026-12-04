---
pr: 12253
title: "fix(collaboration): keep editor viewport and ownership local"
date: 2026-11-26
area: "collaboration"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-canvas/canvas-next-document.tsx"
  - "apps/web/src/features/block-canvas/component/Block.tsx"
  - "apps/web/src/features/block-canvas/component/CanvasDocument.tsx"
  - "apps/web/src/lib/core/block.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test/canvas-viewport-preview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test/canvas-viewport-synthetic-source.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test/canvas-viewport.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test/canvas-viewport.html"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test/canvas-viewport.playwright.config.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test/canvas-viewport.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test/canvas-viewport.vite.config.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentCard.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentCard.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/loroSyncState.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/preserveStoredLocalStatus.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/projectSharedMarkdownState.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils.ts"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: enriched
---

# fix(collaboration): keep editor viewport and ownership local

[#12253](https://github.com/macro-inc/macro/pull/12253), merged 2026-11-26.

## Symptom

Moving the camera in an embedded canvas could emit a shared Markdown update and interfere with another viewer's camera. Ordinary writes could also persist peer-local editor ownership.

## Root cause

Canvas navigation reached the host card's export path, and shared Lexical payloads could include local viewport and ownership state.

## Fix

The embedded canvas keeps navigation out of the host write path. The Lexical synchronization code preserves legacy values without replacing them with the current peer's local state.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/loroSyncState.test.ts`, `component/decorator/DocumentCard.test.tsx`, and the collaboration `canvas-viewport.browser.e2e.ts` suite cover legacy payloads, peer-local state, and two-editor behavior.

## Prior art

None found.
