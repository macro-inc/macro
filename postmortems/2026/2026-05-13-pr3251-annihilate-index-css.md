---
pr: 3251
title: "fix(ui): annihilate index.css"
date: 2026-05-13
area: "ui"
crates: []
paths:
  - "js/app/packages/app/asset/fonts/OoohBaby-Regular.woff2"
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitTabs.tsx"
  - "js/app/packages/app/index.css"
  - "js/app/packages/block-canvas/component/SelectionRenderer.tsx"
  - "js/app/packages/block-email/component/EmailMessageBody.tsx"
  - "js/app/packages/block-email/component/date-selector.tsx"
  - "js/app/packages/block-pdf/PdfViewer/InternalPDFViewer.ts"
  - "js/app/packages/block-pdf/PdfViewer/overlay.css"
  - "js/app/packages/block-pdf/PdfViewer/pdf_viewer.css"
  - "js/app/packages/block-pdf/component/DefinitionLookup/DefinitionsAccordion.tsx"
  - "js/app/packages/block-pdf/component/DefinitionLookup/OpenRefInNewTabIcon.tsx"
  - "js/app/packages/block-pdf/component/placeables/Signature.tsx"
  - "js/app/packages/block-project/component/ProjectCreateMenu.tsx"
  - "js/app/packages/core/component/FormControls/ActionSequence.tsx"
  - "js/app/packages/core/component/FormControls/MiniToggleSwitch.tsx"
  - "js/app/packages/core/component/FormControls/SegmentControls.tsx"
  - "js/app/packages/core/component/FormControls/ToggleButton.tsx"
  - "js/app/packages/core/component/FormControls/ToggleSwitch.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/MarkdownImage.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/MarkdownVideo.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/misc/TableCellResizer.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/styles.css"
  - "js/app/packages/core/component/Properties/component/modal/shared/PropertyDateSelector.tsx"
  - "js/app/packages/core/component/Resize/Resize.tsx"
  - "js/app/packages/core/component/Toast/Toast.tsx"
  - "js/app/packages/theme/components/ThemeList.tsx"
severity: user-facing
source: enriched
---

# fix(ui): annihilate index.css

[#3251](https://github.com/macro-inc/macro/pull/3251), merged 2026-05-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`js/app/packages/app/index.css` reduces its global utilities and declares inline Tailwind sources for dynamic classes. Callers such as `Launcher.tsx`, `SplitTabs.tsx`, and `SelectionRenderer.tsx` replace removed utilities with standard transitions, styles, and cursor values.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
