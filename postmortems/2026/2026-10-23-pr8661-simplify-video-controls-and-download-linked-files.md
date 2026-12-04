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
source: backfilled
---

# fix(downloads): simplify video controls and download linked files

[#8661](https://github.com/macro-inc/macro/pull/8661), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

Video footers add noise, and system Share duplicates Macro's existing Share control on desktop. Linked video previews also lack a download action. Download confirmations repeat the filename and add unnecessary instructions.

## Fix

- Replace channel video footers with Download and expand controls shown on hover or keyboard focus, always visible on touch.
- Add Download to linked video preview cards using the current document version and original filename.
- Keep system Share inside the mobile Download menu; desktop headers retain Macro's existing Share control.
- Keep download confirmations title-only, preserving progress, cancellation, retry, and native save behavior.
- Share file loading through the query layer, with metadata, location, and transfer spans explicitly attached to the download trace.
- Update the download walkthroughs and isolate the browser fixture's Vite cache from the app server.

[Channel hover controls](http://100.118.55.19:8724/implementation/download-hover-channel.png) · [Linked video preview](http://100.118.55.19:8724/implementation/download-linked-video.png) · [Drive video header](http://100.118.55.19:8724/implementation/download-drive-video.png)

[Mobile Download menu](http://100.118.55.19:8724/implementation/download-mobile-menu.png) (browser touch emulation with Web Share capability mocked).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/FileDownload/browser-test/download.browser.e2e.ts`
- `apps/web/src/lib/core/component/FileDownload/browser-test/main.tsx`
- `apps/web/src/lib/core/component/FileDownload/browser-test/vite.config.ts`

## Prior art

_not recorded_
