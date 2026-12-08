---
pr: 13763
title: "fix(drive): give a file that can't be shown its menu in Drive, Home and beside its list"
date: 2026-12-04
area: "drive"
crates:
  - "web"
  - "docs"
paths:
  - "apps/docs/product/drive.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/entity-detail/EntityDetail.tsx"
  - "apps/web/src/components/entity-detail/EntityDetailBreadcrumbItem.tsx"
  - "apps/web/src/components/entity-detail/FileSplitHeader.tsx"
  - "apps/web/src/features/drive-view/browser-test/unavailable-file-menu.browser.e2e.ts"
  - "apps/web/src/features/drive-view/browser-test/unavailable-file-menu.html"
  - "apps/web/src/features/drive-view/browser-test/unavailable-file-menu.tsx"
  - "apps/web/src/features/drive-view/browser-test/vite.config.ts"
  - "apps/web/src/features/drive-view/components/DriveDetailView.tsx"
  - "apps/web/src/features/home/components/HomeEntityDetailRouteView.tsx"
  - "apps/web/src/lib/core/component/views/mobile/preview-unavailable.tsx"
  - "apps/web/src/lib/core/component/views/preview-unavailable-header.tsx"
  - "apps/web/src/lib/core/component/views/shared/preview-unavailable-parts.ts"
  - "apps/web/src/lib/core/component/views/shared/unavailable-file-menu.tsx"
  - "docs/agent-guide/files.md"
  - "postmortems/2026/2026-12-04-pr13763-give-a-file-that-can-t-be-shown-its-menu-in-drive-home-and-beside-its-list.md"
severity: user-facing
source: written
---

# fix(drive): give a file that can't be shown its menu in Drive, Home and beside its list

[#13763](https://github.com/macro-inc/macro/pull/13763).

## Symptom

A damaged PDF opened in place from Drive on a computer showed its name and
Share at the top but no file menu, so it couldn't be renamed, moved to a
folder or deleted from there. The same was true on Home, beside the list on a
tablet, for any file type Drive and Home show in place, and while a file was
still loading. A readable file opened the same way has the menu.

## Root cause

A file view brings its own header only once it loads. While it can't be
shown, the panel's header comes from the host: Drive's and Home's
breadcrumbs, or the touch header beside a list. Those named the file but left
the menu out, waiting for the access a load would have brought, so a file
whose load failed never got one.

## Fix

Each of those headers renders `UnavailableFileMenu`, which reads the file's
metadata and access from their queries, as the Word editor's unavailable
header does: Rename, Move to folder and Delete, with Share on touch. The Word
editor's header now renders the same component.

## How it was found

A dev check of the Word editor's unavailable header (#13745) opened a damaged
PDF from Drive for comparison and found it had no menu.

## Prevention

A backend-free browser test mounts the hosts' own headers beside the load
gate's failed panel, for a PDF and an image and with touch emulated, and opens
the menu; it fails without the fix. Every host of a file that can't be shown
now gets its menu from one component.

## Prior art

- [#13745](https://github.com/macro-inc/macro/pull/13745) postmortems/2026/2026-12-04-pr13745-keep-a-file-s-name-and-menu-above-its-unavailable-panel-on-desktop.md: gave the Word editor's and PDF block's unavailable panel its name and menu on desktop; this does the same for Drive's and Home's file views.
- [#13707](https://github.com/macro-inc/macro/pull/13707) postmortems/2026/2026-12-04-pr13707-show-a-damaged-pdf-s-panel-instead-of-the-app-s-error-page.md: added the damaged PDF's panel whose header lacked the menu.
