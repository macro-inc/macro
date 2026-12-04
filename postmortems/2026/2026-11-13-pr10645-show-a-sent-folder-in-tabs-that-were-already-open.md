---
pr: 10645
title: "fix(folder-upload): show a sent folder in tabs that were already open"
date: 2026-11-13
area: "folder-upload"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/util/userScopedStorage.test.ts"
  - "apps/web/src/lib/core/util/userScopedStorage.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/pendingFolderUploads.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/pendingFolderUploads.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/upload-native.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/upload.ts"
  - "docs/agent-guide/files.md"
severity: user-facing
source: backfilled
---

# fix(folder-upload): show a sent folder in tabs that were already open

[#10645](https://github.com/macro-inc/macro/pull/10645), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

A sent folder's progress shows again after a reload and in a newly opened tab of the same account, because pending folders are remembered per account in localStorage. A tab that was already open when another tab sent the folder read that storage only when it loaded, so it showed nothing, even after the sending tab closed.

## Fix

```
tab A sends folder ──► remember {requestId, name, sentAt}   (localStorage)
                                   │
                     "storage" event, other tabs only
                                   ▼
tab B (already open, same account) ──► follow it as a newly loaded tab does:
                                       Processing <folder> ──► end toast
```

- `useResumeFolderUploads` listens for `storage` events on the signed-in account's key while it is mounted. A change follows any pending folder the tab isn't following yet, the same way a freshly loaded tab does.
- Browsers fire `storage` only in other tabs, so the sending tab gets no event and shows no second indicator.
- `userScopedStorageKey` exposes the key `createUserScopedStorage` writes, so the listener matches it without copying the format.
- A tab now remembers every request it has followed rather than dropping it when the folder ends. If another tab writes a settled record back, the end toast still shows only once in that tab.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/util/userScopedStorage.test.ts`
- `apps/web/src/lib/service-clients/service-storage/util/pendingFolderUploads.test.ts`
- `apps/web/src/lib/service-clients/service-storage/util/upload-native.test.ts`

## Prior art

_not recorded_
