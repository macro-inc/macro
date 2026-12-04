---
pr: 8661
title: "fix(downloads): simplify video controls and download linked files"
date: 2026-10-23
area: "downloads"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Media/MediaGrid.tsx"
  - "apps/web/src/features/drive-view/queries/file-document.ts"
  - "apps/web/src/features/drive-view/queries/unknown-document.ts"
  - "apps/web/src/features/drive-view/queries/video-document.ts"
  - "apps/web/src/features/drive-view/views/UnknownDetail.tsx"
  - "apps/web/src/features/drive-view/views/VideoDetail.tsx"
  - "apps/web/src/lib/core/component/DocumentDownloadButton.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "apps/web/src/lib/core/component/FileDownload.tsx"
  - "apps/web/src/lib/core/component/FileDownload/browser-test/download.browser.e2e.ts"
  - "apps/web/src/lib/core/component/FileDownload/browser-test/main.tsx"
  - "apps/web/src/lib/core/component/FileDownload/browser-test/vite.config.ts"
  - "apps/web/src/lib/core/util/createFileDownload.ts"
  - "apps/web/src/lib/queries/storage/file-document.ts"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/files.md"
severity: user-facing
source: enriched
---

# fix(downloads): simplify video controls and download linked files

[#8661](https://github.com/macro-inc/macro/pull/8661), merged 2026-10-23.

## Symptom

Linked video previews had no download action, and channel videos used a separate controls footer.

## Root cause

_not recorded_

## Fix

Add a shared download path using the current document version and original filename. Move channel video Download and Expand to hover, focus, and touch controls, and keep system Share in the mobile Download menu. Simplify confirmation copy and trace the shared file loading path.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
