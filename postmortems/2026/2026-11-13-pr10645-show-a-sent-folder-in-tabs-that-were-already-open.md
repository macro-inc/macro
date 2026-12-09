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
source: enriched
---

# fix(folder-upload): show a sent folder in tabs that were already open

[#10645](https://github.com/macro-inc/macro/pull/10645), merged 2026-11-13.

## Symptom

An already-open tab did not show progress for a folder sent from another tab of the same account.

## Root cause

`useResumeFolderUploads` read the pending upload store only when it mounted.

## Fix

The hook listens for `storage` events on the key from `userScopedStorageKey`. It follows new request IDs and remembers settled ones to avoid showing duplicate outcome toasts.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/service-clients/service-storage/util/pendingFolderUploads.test.ts` and `upload-native.test.ts` cover cross-tab behavior, and `apps/web/src/lib/core/util/userScopedStorage.test.ts` checks the key helper.

## Prior art

- [#10581](https://github.com/macro-inc/macro/pull/10581): Added persistence and load-time resumption for sent folders.
