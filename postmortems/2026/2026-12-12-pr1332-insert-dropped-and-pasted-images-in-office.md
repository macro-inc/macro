---
pr: 1332
title: "fix(office): insert dropped and pasted images in Slides, Spreadsheet, and Word"
date: 2026-12-12
area: "office"
crates:
  - "docx_engine"
  - "web"
paths:
  - "apps/web/src/features/block-pptx/primitives/create-clipboard.ts"
  - "apps/web/src/features/block-pptx/primitives/create-editor-commands.ts"
  - "apps/web/src/features/block-pptx/views/pptx-editor.tsx"
  - "apps/web/src/features/block-spreadsheet/browser-test/drawings.browser.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetGrid.test.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetGrid.tsx"
  - "apps/web/src/features/block-spreadsheet/primitives/create-drawing-actions.ts"
  - "apps/web/src/features/block-spreadsheet/views/SpreadsheetEditor.tsx"
  - "apps/web/src/features/block-write/core/clipboard.test.ts"
  - "apps/web/src/features/block-write/core/clipboard.ts"
  - "apps/web/src/features/block-write/views/DocxEditorView.tsx"
  - "apps/web/src/features/block-write/views/DocxPages.tsx"
  - "apps/web/src/lib/core/component/OfficeImageDrop/OfficeImageDropOverlay.tsx"
  - "apps/web/src/lib/core/component/OfficeImageDrop/create-office-image-drop.test.tsx"
  - "apps/web/src/lib/core/component/OfficeImageDrop/create-office-image-drop.ts"
  - "apps/web/src/lib/core/component/OfficeImageDrop/office-image-clipboard.ts"
  - "apps/web/src/lib/core/component/OfficeImageDrop/office-image-drop-core.test.ts"
  - "apps/web/src/lib/core/component/OfficeImageDrop/office-image-drop-core.ts"
  - "apps/web/src/lib/core/docx-engine/types.ts"
  - "apps/web/tests/engines/pptx/pptx-pictures.browser.e2e.ts"
  - "crates/engines/docx/docx_engine/src/document.rs"
  - "crates/engines/docx/docx_engine/src/edit.rs"
  - "crates/engines/docx/docx_engine/src/edit/clip.rs"
  - "crates/engines/docx/docx_engine/src/edit/image.rs"
  - "crates/engines/docx/docx_engine/src/edit/test.rs"
severity: user-facing
source: written
---

# fix(office): insert dropped and pasted images in Slides, Spreadsheet, and Word

[#1332](https://github.com/macro-inc/macro-internal/pull/1332).

## Symptom

Dragging an image file from the OS or from the sidebar onto Slides (`block-pptx`), Spreadsheet (`block-spreadsheet`), or Word (`block-write`) navigated or replaced the tab instead of inserting the image into the open document. Copying and pasting images via `Cmd+C` / `Cmd+V` (`Ctrl+C` / `Ctrl+V`) also failed across Office editors when focus sat outside inner text inputs, when pasting system clipboard images into Spreadsheet or Word, or when copying an image to paste across editors.

## Root cause

None of the three Office editors registered DOM `dragover`/`drop` handlers for files (leaving browser default file navigation unblocked on both web and desktop) or `ItemDndProvider` `createDroppable` targets for in-app Drive image entity drags. On the clipboard path: Slides only bound clipboard handlers to the inner `stage` and omitted `image/png` export on single-picture copy and image paste in `onTextPaste`; Spreadsheet `pasteCells` ignored non-`text/plain` clipboard items and had no image drawing copy/cut/paste; and Word's `docx_native_engine` lacked `EditOp::InsertImage`, `Clip.images` export on `copy_selection`, and CRDT random part/relationship ID wiring in `Document::open_with_ids`.

## Fix

Added a shared `OfficeImageDrop` primitive (`createOfficeImageDrop`, `OfficeImageDropOverlay`, `office-image-drop-core.ts`, `office-image-clipboard.ts`) that handles both native file/HTML-image drops (preventing browser navigation even in read-only mode while preserving internal `text/plain` drags) and `ItemDndProvider` Drive image drags, alongside generation-guarded `image/png` clipboard writes, Excel HTML `<table>` paste guarding, and `SplitPanel`-aware document clipboard ownership. Added `EditOp::InsertImage`, `Clip.images` export, `Package::use_random_ids` in `Document::open_with_ids`, and unique `wp:docPr/@id` allocation/renumbering in `docx_native_engine`, and wired all three Office editors to the shared drop and clipboard primitives.

## How it was found

User report and code inspection of `block-pptx`, `block-spreadsheet`, `block-write`, and `docx_native_engine`.

## Prevention

Added Rust unit tests in `crates/engines/docx/docx_engine/src/edit/test.rs` (inline image insert/render/round-trip/undo, concurrent collaborative CRDT media/rel ID uniqueness, duplicate `wp:docPr/@id` uniqueness on insert and same-doc paste, `u32::MAX` wrap, and XML single-escaping), Vitest unit/component tests in `OfficeImageDrop/`, `block-write/core/clipboard.test.ts`, and `block-spreadsheet/components/SpreadsheetGrid.test.tsx`, and Chromium Playwright E2E tests in `drawings.browser.e2e.ts` and `pptx-pictures.browser.e2e.ts`.

## Prior art

- [#11494](https://github.com/macro-inc/macro/pull/11494) (`postmortems/2026/2026-11-25-pr11494-accept-item-drops-and-clear-drag-previews.md`): Surfaces handling only native DOM file drops miss in-app Drive entity drags unless they also register an `ItemDndProvider` `createDroppable`.
- [#8170](https://github.com/macro-inc/macro/pull/8170) (`postmortems/2026/2026-10-19-pr8170-restore-browser-file-drop-uploads.md`): Desktop macOS delivers Finder drops as standard DOM `dragover`/`drop` events, so missing DOM `preventDefault` breaks both web and desktop.
- [#6937](https://github.com/macro-inc/macro/pull/6937) (`postmortems/2026/2026-09-24-pr6937-show-dropped-images-and-videos-inline-in-compose.md`): Routing OS and browser image drops through the editor's image-insertion path keeps both consistent.
- [#4623](https://github.com/macro-inc/macro/pull/4623) (`postmortems/2026/2026-07-08-pr4623-drag-over-reply-input-reliably-shows-the-drop.md`): Unhandled or disabled drop surfaces leave default browser file navigation unblocked.
- [#2803](https://github.com/macro-inc/macro/pull/2803) (`postmortems/2026/2026-04-23-pr2803-internal-image-dragging.md`): Internal image drags should be gated with `internalDragExceedsThreshold`.
