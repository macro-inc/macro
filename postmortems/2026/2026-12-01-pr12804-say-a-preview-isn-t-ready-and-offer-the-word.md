---
pr: 12804
title: "fix(documents): say a preview isn't ready and offer the Word original"
date: 2026-12-01
area: "documents"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/drive.mdx"
  - "apps/web/src/features/drive-view/components/FileDetail.test.tsx"
  - "apps/web/src/features/drive-view/components/FileDetail.tsx"
  - "apps/web/src/lib/core/block.test.ts"
  - "apps/web/src/lib/core/block.ts"
  - "apps/web/src/lib/core/component/DocumentBlockContainer.test.tsx"
  - "apps/web/src/lib/core/component/DocumentBlockContainer.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/media/mediaPlugin.ts"
  - "apps/web/src/lib/core/component/PreviewPendingPanel.test.tsx"
  - "apps/web/src/lib/core/component/PreviewPendingPanel.tsx"
  - "apps/web/src/lib/core/internal/BlockLoader.test.tsx"
  - "apps/web/src/lib/core/internal/BlockLoader.tsx"
  - "apps/web/src/lib/core/util/preview-pending.ts"
  - "apps/web/src/lib/i18n/locales/en/common.ts"
  - "apps/web/src/lib/queries/storage/binary-document.test.ts"
  - "apps/web/src/lib/queries/storage/binary-document.ts"
  - "apps/web/src/lib/queries/storage/document-download.test.ts"
  - "apps/web/src/lib/queries/storage/document-download.ts"
  - "docs/agent-guide/files.md"
severity: user-facing
source: backfilled
---

# fix(documents): say a preview isn't ready and offer the Word original

[#12804](https://github.com/macro-inc/macro/pull/12804), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

A Word document opens in the PDF preview, which needs the converted PDF. When the conversion is slow or fails, the document's content stays `pending`, and the viewer gave up after its 15-second location wait with a generic load error: "This PDF couldn't be displayed. Try again" in Drive's file detail on desktop, and "Unable to load this document. Check your internet connection and try again." in the document block on phones. Try again repeated the same wait and the same error, and neither screen offered a way to get the file, so an emailed `.docx` could be neither previewed nor saved from the viewer.

## Fix

```
fetchBinaryDocumentData ── location still `pending` after the wait ──▶ PREVIEW_PENDING
   ├─ Drive file detail (desktop): FileDetailLoadGate ─────────────────┐
   └─ document block (touch): loadResult → PENDING → BlockLoader ──────┤
                                                                       ▼
                                   PreviewPendingPanel: "The preview isn’t ready yet"
                                   ├─ Download  (.docx: rebuilt from its stored parts)
                                   ├─ Try again (reloads the viewer)
                                   └─ bounded readiness wait → reloads the viewer once ready
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/drive-view/components/FileDetail.test.tsx`
- `apps/web/src/lib/core/block.test.ts`
- `apps/web/src/lib/core/component/DocumentBlockContainer.test.tsx`
- `apps/web/src/lib/core/component/PreviewPendingPanel.test.tsx`
- `apps/web/src/lib/core/internal/BlockLoader.test.tsx`
- `apps/web/src/lib/queries/storage/binary-document.test.ts`
- `apps/web/src/lib/queries/storage/document-download.test.ts`

## Prior art

_not recorded_
