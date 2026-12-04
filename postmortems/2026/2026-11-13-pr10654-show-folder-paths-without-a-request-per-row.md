---
pr: 10654
title: "fix(drive): show folder paths without a request per row"
date: 2026-11-13
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/drive-view.tsx"
  - "apps/web/src/features/entity/components/ProjectBreadCrumb.test.ts"
  - "apps/web/src/features/entity/components/ProjectBreadCrumb.tsx"
  - "apps/web/src/features/entity/context/known-folders.ts"
  - "apps/web/src/features/entity/index.ts"
  - "apps/web/src/features/entity/utils/folder-path.test.ts"
  - "apps/web/src/features/entity/utils/folder-path.ts"
  - "apps/web/src/lib/queries/preview/types.ts"
  - "apps/web/src/lib/queries/storage/project-preview.test.ts"
  - "apps/web/src/lib/queries/storage/project-preview.ts"
severity: user-facing
source: backfilled
---

# fix(drive): show folder paths without a request per row

[#10654](https://github.com/macro-inc/macro/pull/10654), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

Drive's root lists every folder the user can reach, at any depth (intended, and unchanged here), and each nested row showed its parent folder's path by sending its own `POST /projects/preview`. After a large folder upload the root fills with that tree's subfolders, so one page load sent up to one request per row (up to 100). My Files does the same for document rows: on a small 13-folder tree, the Drive root sent 4 of these requests and My Files 8.

## Fix

- Drive provides the folders its sidebar already loads through a new `KnownFoldersProvider` (`features/entity/context/known-folders.ts`). `ProjectBreadCrumb` builds the path from them when it knows the folder and every folder above it (`utils/folder-path.ts`), so Drive's rows send no path requests.
- A folder the host doesn't hold, or one whose ancestors it doesn't hold, falls back to the server through the shared preview loader (`previewDataLoader`), which batches the folders asked for together (up to 50 per request) instead of one request per row. The same holds on other surfaces that show folder breadcrumbs.
- The project preview type declares the `path` the REST preview already returns.

On a local stack with that tree, the Drive root and My Files show the same paths with 0 preview requests. Phone rows show no folder breadcrumbs, before or after.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/entity/components/ProjectBreadCrumb.test.ts`
- `apps/web/src/features/entity/utils/folder-path.test.ts`
- `apps/web/src/lib/queries/storage/project-preview.test.ts`

## Prior art

_not recorded_
