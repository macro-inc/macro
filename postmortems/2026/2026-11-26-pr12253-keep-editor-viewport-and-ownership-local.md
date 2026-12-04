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
source: backfilled
---

# fix(collaboration): keep editor viewport and ownership local

[#12253](https://github.com/macro-inc/macro/pull/12253), merged 2026-11-26.

## Symptom

_not recorded_

## Root cause

Embedded canvas navigation can update the Markdown card that hosts it. A
camera movement is local to one viewer. Writing that view to the shared
document can cause another viewer to send a competing camera change.

Lexical also derives node ownership separately on each peer. An ordinary
editor write can carry that local ownership flag into the shared state.

## Fix

- Keep nested canvas navigation out of the host document's write path.
- Preserve existing legacy viewport and ownership values without
  re-emitting a peer's local values on ordinary edits.
- Exercise viewport navigation and legacy payloads with two collaborating
  clients, and verify peer-local ownership stays local.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test/canvas-viewport-preview.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test/canvas-viewport-synthetic-source.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test/canvas-viewport.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test/canvas-viewport.html`
- `apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test/canvas-viewport.playwright.config.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test/canvas-viewport.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test/canvas-viewport.vite.config.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentCard.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/loroSyncState.test.ts`

## Prior art

_not recorded_
