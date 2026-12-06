---
pr: 13918
title: "fix(pptx): select text by double-click, triple-click and drag"
date: 2026-12-04
area: "pptx"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/block-pptx/core/click-count.ts"
  - "apps/web/src/features/block-pptx/core/caret.ts"
  - "apps/web/src/features/block-pptx/primitives/create-slide-editor.ts"
  - "apps/web/src/features/block-pptx/views/pptx-editor.tsx"
  - "apps/web/src/features/block-pptx/components/selection-overlay.tsx"
  - "apps/web/src/features/block-pptx/browser-test/pptx-text-selection.browser.e2e.ts"
  - "apps/web/src/features/block-pptx/core/click-count.test.ts"
  - "apps/web/src/features/block-pptx/core/caret.test.ts"
  - "apps/web/src/features/block-pptx/browser-test/pptx-editor.browser.e2e.ts"
  - "apps/web/src/features/block-pptx/browser-test/collaboration.browser.e2e.ts"
  - "apps/web/src/features/block-pptx/browser-test/README.md"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: written
---

## Symptom

In a slide text box being edited, a double-click did not select the word, a
triple-click did nothing, and dragging did not select text: every press only
moved the caret.

## Root cause

The stage passed `PointerEvent.detail` from `pointerdown` as the click count.
Chrome reports 0 there (only `click` and `mousedown` carry it, and the handled
`pointerdown` suppresses `mousedown`), so no press counted as a single, double
or triple click. The drag anchor was only set for a count of exactly 1, so
drags selected nothing either.

## Fix

The stage counts presses itself (`core/click-count.ts`: same button, within
500 ms and 4 px, a drag ends the run). A double-click selects the word, a
triple-click the paragraph, and a drag from either grows by whole words or
paragraphs. A double-click on a text box not being edited starts editing with
the word selected, and presses made while the first layout loads apply once
it lands, and only while that load is running.

## How it was found

Reported from the editor on a real uploaded deck; reproduced in headless
Chrome by logging the events: `pointerdown` had `detail` 0 while `click` and
`dblclick` had 2.

## Prevention

`pptx-text-selection.browser.e2e.ts` presses and drags in real Chromium for
each gesture; `core/click-count.test.ts` covers the counter.

## Prior art

No earlier fix. `block-write/views/DocxPages.tsx` (#7466/#7487) and
`block-fig/views/text-editor.tsx` (#7463) count clicks by hand for the same
reason, each with its own copy; a shared helper is a candidate later.
