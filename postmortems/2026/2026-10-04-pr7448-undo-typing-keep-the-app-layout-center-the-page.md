---
pr: 7448
title: "fix(docx): undo typing, keep the app layout, center the page, open from Home"
date: 2026-10-04
area: "docx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-write/browser-test/collaboration.browser.e2e.ts"
  - "apps/web/src/features/block-write/core/editor-bridge.ts"
  - "apps/web/src/features/block-write/core/text-offsets.test.ts"
  - "apps/web/src/features/block-write/core/text-offsets.ts"
  - "apps/web/src/features/block-write/primitives/create-docx-editor.ts"
  - "apps/web/src/features/block-write/views/DocxEditorView.tsx"
  - "apps/web/src/features/home/home-route-schema.test.ts"
  - "apps/web/src/features/home/home-route-schema.ts"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: enriched
---

# fix(docx): undo typing, keep the app layout, center the page, open from Home

[#7448](https://github.com/macro-inc/macro/pull/7448), merged 2026-10-04.

## Symptom

Immediate undo after typing did nothing in DOCX. The editor also shifted the app layout, left the page off-center, and failed to open DOCX previews from Home.

## Root cause

Typing waited for an idle commit. The editor chrome stylesheet was unscoped, the page gutters were asymmetric, and `homePreviewRouteParams` rejected the `write` block.

## Fix

Flush pending typing before undo and redo, and restore the caret after repaint. Scope full HTML renders in `editor-bridge.ts`, center the page in `DocxEditorView.tsx`, and accept `write` in the Home route schema.

## How it was found

The four issues were reported from development. The new browser test failed at immediate undo before the fix.

## Prevention

Extend `block-write/browser-test/collaboration.browser.e2e.ts` with immediate undo, redo, caret, and margin checks. Add cases in `text-offsets.test.ts` and `home-route-schema.test.ts`.

## Prior art

None found.
