---
pr: 10581
title: "fix(folder-upload): show a sent folder's progress again after a reload"
date: 2026-11-12
area: "folder-upload"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/AppProviders.tsx"
  - "apps/web/src/lib/queries/auth/cached-user-id.ts"
  - "apps/web/src/lib/queries/preview/preview.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/folderUploadStatus.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/folderUploadStatus.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/pendingFolderUploads.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/pendingFolderUploads.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/upload-native.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/upload.ts"
  - "docs/agent-guide/files.md"
severity: user-facing
source: enriched
---

# fix(folder-upload): show a sent folder's progress again after a reload

[#10581](https://github.com/macro-inc/macro/pull/10581), merged 2026-11-12.

## Symptom

Reloading or crashing a tab while the server unpacked an uploaded folder removed its progress indicator and final outcome toast.

## Root cause

The pending upload identifiers lived only in the active page's tracking state.

## Fix

`pendingFolderUploads.ts` stores sent jobs in account-scoped browser storage. `AppProviders.tsx` resumes following those jobs after identifying the account and forgets them after the terminal result.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/service-clients/service-storage/util/pendingFolderUploads.test.ts`, `folderUploadStatus.test.ts`, and `upload-native.test.ts` cover persistence and status tracking.

## Prior art

None found.
