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
source: enriched
---

# fix(documents): say a preview isn't ready and offer the Word original

[#12804](https://github.com/macro-inc/macro/pull/12804), merged 2026-12-01.

## Symptom

A Word preview still being prepared could show a generic connection or document error
without offering the original file.

## Root cause

The binary loader mapped a still-pending storage location to an invalid document after
its wait ended. Both viewer paths therefore selected their failure UI.

## Fix

`apps/web/src/lib/queries/storage/binary-document.ts` returns a pending-preview error
and the block loader propagates it. Drive and the block container show
`PreviewPendingPanel.tsx`, which offers retry, bounded readiness polling, and DOCX
download. `document-download.ts` retries when the parts are temporarily unavailable.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/storage/binary-document.test.ts`, `document-download.test.ts`,
and `apps/web/src/lib/core/component/PreviewPendingPanel.test.tsx` cover pending state
and recovery. Drive and block viewer tests cover rendering that state.

## Prior art

None found.
