---
pr: 6805
title: "fix(drive): missing file operations from entity detail file menu"
date: 2026-09-22
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/components/entity-detail/EntityDetail.tsx"
  - "apps/web/src/features/block-pdf/component/TopBar.tsx"
  - "apps/web/src/features/block-pdf/queries/export-docx.ts"
  - "apps/web/src/features/block-pdf/util/pdf-file-actions.ts"
  - "apps/web/src/features/drive-view/components/DriveDetailView.tsx"
  - "apps/web/src/features/drive-view/components/FileDetailBreadcrumbItem.tsx"
  - "apps/web/src/features/drive-view/components/file-detail-operations.tsx"
  - "apps/web/src/features/drive-view/util/document-download-name.ts"
  - "apps/web/src/features/drive-view/util/download-with-progress.tsx"
  - "apps/web/src/features/drive-view/util/file-detail-context.ts"
  - "apps/web/src/features/drive-view/views/CanvasDetail.tsx"
  - "apps/web/src/features/drive-view/views/CodeDetail.tsx"
  - "apps/web/src/features/drive-view/views/ImageDetail.tsx"
  - "apps/web/src/features/drive-view/views/MarkdownDetail.tsx"
  - "apps/web/src/features/drive-view/views/PdfDetail.tsx"
  - "apps/web/src/features/drive-view/views/UnknownDetail.tsx"
  - "apps/web/src/features/drive-view/views/VideoDetail.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(drive): missing file operations from entity detail file menu

[#6805](https://github.com/macro-inc/macro/pull/6805), merged 2026-09-22.

## Symptom

The Drive file detail surface lacked file operations available in file blocks.

## Root cause

_not recorded_

## Fix

The detail surface gains access to shared file actions. PDF export and print logic moves out of `TopBar.tsx` into shared operation code, with DOCX export backed by `fetchExportedDocx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
