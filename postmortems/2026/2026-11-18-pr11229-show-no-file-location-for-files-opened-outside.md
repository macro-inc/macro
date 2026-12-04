---
pr: 11229
title: "fix(drive): show no file location for files opened outside Drive"
date: 2026-11-18
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/components/DriveDetailView.tsx"
  - "apps/web/src/features/drive-view/context/drive-context.tsx"
  - "apps/web/src/features/drive-view/drive-detail-navigation.test.tsx"
  - "apps/web/src/features/drive-view/drive-detail-navigation.tsx"
  - "apps/web/src/features/drive-view/drive-host-actions.ts"
  - "apps/web/src/features/drive-view/primitives/drive-detail-trail.ts"
  - "apps/web/src/features/drive-view/views/drive-breadcrumbs.tsx"
  - "apps/web/src/features/drive-view/views/drive-sidebar.tsx"
  - "apps/web/src/features/drive-view/views/drive-workspace.tsx"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/files.md"
severity: user-facing
source: backfilled
---

# fix(drive): show no file location for files opened outside Drive

[#11229](https://github.com/macro-inc/macro/pull/11229), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Every document opened from outside Drive (an email or channel attachment, search, Home, a link) lands on Drive's root route, which is the My Files tab, so its File location row read `My Files ›` even for email attachments and files shared with the viewer, which My Files never lists. The client cannot tell which list, or which email, such a file belongs to, so the row now shows no location instead of a wrong one.

## Fix

Folder and tab document routes (`/drive/folder/<id>/…`, `/drive/shared/…`, `/drive/recent/…`) are only ever reached from those lists, so they keep naming their location, including when rebuilt from the URL alone. The root route is shared by My Files and every outside open, so there Drive names My Files only when the detail's history entry records that it was opened from the My Files list (`fromList` on the trail's first target, which survives reload and Back/Forward).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/drive-view/drive-detail-navigation.test.tsx`

## Prior art

_not recorded_
