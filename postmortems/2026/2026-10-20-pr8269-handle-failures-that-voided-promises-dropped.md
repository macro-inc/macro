---
pr: 8269
title: "fix(web): handle failures that voided promises dropped"
date: 2026-10-20
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/AiFilterInput.tsx"
  - "apps/web/src/features/block-call/component/use-call-again.ts"
  - "apps/web/src/features/block-channel/component/Compose.tsx"
  - "apps/web/src/features/block-fig/primitives/create-fig-editor.ts"
  - "apps/web/src/features/block-fig/views/fig-viewer.tsx"
  - "apps/web/src/features/block-md/component/MarkdownPopup.tsx"
  - "apps/web/src/features/block-pdf/component/PdfDocument.test.tsx"
  - "apps/web/src/features/block-pdf/component/PdfDocument.tsx"
  - "apps/web/src/features/block-pptx/components/effects-pane.tsx"
  - "apps/web/src/features/block-pptx/components/stage-context-menu.tsx"
  - "apps/web/src/features/block-pptx/primitives/create-slide-editor.ts"
  - "apps/web/src/features/block-pptx/views/pptx-editor.tsx"
  - "apps/web/src/features/block-psd/primitives/create-canvas-tools.ts"
  - "apps/web/src/features/block-psd/primitives/create-psd-commands.ts"
  - "apps/web/src/features/block-psd/views/layers-panel.tsx"
  - "apps/web/src/features/block-psd/views/psd-editor.tsx"
  - "apps/web/src/features/block-psd/views/text-editor.tsx"
  - "apps/web/src/features/block-write/primitives/create-docx-editor.ts"
  - "apps/web/src/features/channel/Call/CallStartedNotifier.tsx"
  - "apps/web/src/features/drive-view/views/PdfDetail.tsx"
  - "apps/web/src/lib/core/collab-surface/createCollabSurface.ts"
  - "apps/web/src/lib/core/component/Emoji/emojis.ts"
  - "apps/web/src/lib/core/fig-engine/client.ts"
severity: user-facing
source: enriched
---

# fix(web): handle failures that voided promises dropped

[#8269](https://github.com/macro-inc/macro/pull/8269), merged 2026-10-20.

## Symptom

Failed web actions could surface no feedback or leave editors stuck. A failed text-layer read could leave a broken editor open, after which Escape deleted the existing layer.

## Root cause

Several action handlers discarded rejected promises or relied on generic logging, so feature state and error feedback were not restored.

## Fix

The slide, vector, image, and PDF editor paths handle their own failures and restore state. `Compose.tsx` and `use-call-again.ts` surface send and call failures, and `AiFilterInput.tsx` reports rejected filters and clears the spinner.

## How it was found

A review of discarded promises found the gaps, and a PDF location timeout had escaped on main.

## Prevention

`apps/web/src/features/block-pdf/component/PdfDocument.test.tsx` covers location and leave-save errors.

## Prior art

- [#8265](https://github.com/macro-inc/macro/pull/8265): Part of the voided-promise review that found the issues.
- [#8267](https://github.com/macro-inc/macro/pull/8267): Added the common reporting wrapper used before the feature-level recovery changes.
