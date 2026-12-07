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
source: enriched
---

# fix(drive): show folder paths without a request per row

[#10654](https://github.com/macro-inc/macro/pull/10654), merged 2026-11-13.

## Symptom

Drive and My Files could issue one folder-path request per visible nested row.

## Root cause

`ProjectBreadCrumb` fetched the folder preview for each row even when the Drive sidebar already held the folder hierarchy.

## Fix

`drive-view.tsx` gives rows the known folders through `KnownFoldersProvider`. The breadcrumb builds complete local paths and falls back to preview requests for missing ancestors.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/entity/utils/folder-path.test.ts`, `components/ProjectBreadCrumb.test.ts`, and `apps/web/src/lib/queries/storage/project-preview.test.ts` cover path reuse and fallback.

## Prior art

None found.
