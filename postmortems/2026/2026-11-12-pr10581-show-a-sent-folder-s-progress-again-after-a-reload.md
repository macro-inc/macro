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
source: backfilled
---

# fix(folder-upload): show a sent folder's progress again after a reload

[#10581](https://github.com/macro-inc/macro/pull/10581), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

After a folder's zip is sent, the server can take minutes to unpack it. If the page reloaded during that time, or the tab crashed, the upload indicator disappeared and no toast ever said how the folder ended. A tab opened in the meantime knew nothing about it either. The folder still appeared in Drive later, but the outcome went unreported, including a partial or failed upload.

## Fix

```
zip sent ──► remember {requestId, name, sentAt} under the signed-in account (localStorage)
         ──► follow as today: status poll + websocket push ──► end toast ──► forget

page load (AppProviders) ──► any remembered for this account?
                              no  ──► nothing loads
                              yes ──► show each as "Processing <folder>",
                                      follow the same way ──► end toast ──► forget
```

- `pendingFolderUploads.ts` keeps the records with `createUserScopedStorage`, the per-user localStorage store that `makePersistedState` storages use. Every write re-reads storage first, so two tabs that send folders at the same time keep each other's records. A `makePersistedState` signal holds an in-memory copy as the source of truth, and its next write would drop a record another tab added.
- `useResumeFolderUploads` runs in `AppProviders` when the user id is known. It reads storage and starts following only when something is pending. It reaches `upload.ts` through a dynamic import only because `upload.ts` imports it; that module is already in the startup bundle.
- `settleFolderUpload` now serves both the live follow and the resumed one. It records each request it follows in this tab, so a tab never follows a request twice. It clears the record at every outcome, including "Couldn't confirm".
- `waitForFolderUpload` takes the send time. A folder still unfinished 90 minutes after it was sent, past every attempt the queue gives the extractor (five, 15 minutes each), ends as unknown right away. Without that, a dead request would show Processing for 16 minutes on every load for a day.
- `cachedUserId` moves to `@queries/auth/cached-user-id`, shared with the preview cache writes that had a private copy.
- The `folder_upload.server` span records `folder_upload.resumed`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/service-clients/service-storage/util/folderUploadStatus.test.ts`
- `apps/web/src/lib/service-clients/service-storage/util/pendingFolderUploads.test.ts`
- `apps/web/src/lib/service-clients/service-storage/util/upload-native.test.ts`

## Prior art

_not recorded_
