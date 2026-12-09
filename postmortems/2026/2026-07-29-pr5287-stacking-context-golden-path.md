---
pr: 5287
title: "fix: stacking context golden path"
date: 2026-07-29
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/side-panel/SidePanel.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitLabel.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
  - "apps/web/src/components/app/split-layout/layers.ts"
  - "apps/web/src/features/block-automation/component/Automation.tsx"
  - "apps/web/src/features/block-call/component/CallRecording/CallRecordingSplitHeader.tsx"
  - "apps/web/src/features/block-channel/component/Top.tsx"
  - "apps/web/src/features/block-code/component/CodeFileTypeChip.tsx"
  - "apps/web/src/features/block-code/component/cmTheme.ts"
  - "apps/web/src/features/block-md/component/MarkdownPopup.tsx"
  - "apps/web/src/features/block-pdf/PdfViewer/InternalPDFViewer.ts"
  - "apps/web/src/features/block-pdf/component/DefinitionLookup/index.tsx"
  - "apps/web/src/features/channel/Media/MediaViewerDialog.tsx"
  - "apps/web/src/features/command/mobile/MobileSearch.tsx"
  - "apps/web/src/features/settings/Team.tsx"
  - "apps/web/src/index.css"
  - "apps/web/src/lib/core/comments/MeasureContainer.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ChatAttachMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/GenerateMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/blame-tooltip/BlameTooltip.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/searchHighlight.tsx"
  - "apps/web/src/lib/core/component/Lightbox/LightboxChrome.tsx"
  - "apps/web/src/lib/core/component/Lightbox/LightboxToolbar.tsx"
  - "apps/web/src/lib/core/constant/stackingContext.ts"
  - "apps/web/tailwind-plugins/zIndex.ts"
severity: user-facing
source: enriched
---

# fix: stacking context golden path

[#5287](https://github.com/macro-inc/macro/pull/5287), merged 2026-07-29.

## Symptom

_not recorded_

## Root cause

The application defined z-index values in both `index.css` and `stackingContext.ts`.

## Fix

Centralize layer values in `index.css` and switch split chrome, headers, and overlay components to use the corresponding CSS classes. Remove the TypeScript layer definitions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
