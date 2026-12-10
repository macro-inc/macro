---
pr: 552
title: "fix(drive): refresh Drive lists when files and folders finish uploading"
date: 2026-12-10
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/queries/drive-data-source.test.ts"
  - "apps/web/src/features/drive-view/queries/drive-data-source.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/upload-native.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/upload.ts"
  - "postmortems/2026/2026-12-10-pr552-refresh-drive-lists-when-files-and-folders-finish-uploading.md"
severity: user-facing
source: written
---

# fix(drive): refresh Drive lists when files and folders finish uploading

[#552](https://github.com/macro-inc/macro-internal/pull/552).

## Symptom

After uploading a file in Drive, the uploaded item did not appear in the Drive list (My Drive or Recent) until navigating to another view and returning.

## Root cause

Two gaps prevented uploaded files and folders from entering mounted Drive lists:

- Commit `a7da9bd75b5` (`#12766`) removed the legacy `refetchSoupEntity` calls from `handleFileUpload.ts` without replacing them with GraphQL Soup refreshes (`{ ownTouch: true, refreshGraphql: true }`), unlike document and folder creation paths (`create.ts`, `create-spreadsheet.ts`, `projects.ts`). Because Drive's `My Drive` and folder queries include catalog filters (`databaseFilter` / `formFilter`), they are unmaintained by the local predicate index and rely on `refreshActiveGraphqlSoupQueries`, while `Recent` (`TOUCHED_BY_ME`) is a server-sorted feed that ignores raw `SoupUpdated` pushes.
- `driveInsertFilter` in `drive-data-source.ts` (left over from REST Soup inserts that lacked attachment metadata) rejected every inserted document when `scope !== 'all'`. Because `createFeedInsertRows` already evaluates Drive's `documentFilter` (including `isEmailAttachment`) via `cacheProjection`, `takesInserts` returned `true` so `refetchSoupEntity` skipped network-refetching `Recent`, and `driveInsertFilter` then dropped the inserted document in JS.

## Fix

- In `apps/web/src/lib/service-clients/service-storage/util/upload.ts`, `uploadWithProgress` now captures `cacheSessionGeneration` before creating the document and calls `refetchSoupEntity(documentId, 'document', { ownTouch: true, refreshGraphql: true })` once upload finalization finishes if the session is still current. `uploadFolderZip` and `followResumedFolderUpload` similarly pass their captured session generation into `settleFolderUpload`, which calls `refetchSoupEntity(projectId, 'project', { ownTouch: true, refreshGraphql: true })` and `refreshActiveGraphqlFoldersQueries()` on `completed` and `partially_completed` outcomes.
- Removed the obsolete `driveInsertFilter` in `apps/web/src/features/drive-view/queries/drive-data-source.ts` so cache-verified documents evaluated by `createFeedInsertRows` render immediately in Drive `Recent`.

## How it was found

Reproduced in development by uploading an `.xlsx` file from Drive's New menu on both `My Drive` and `Recent` while observing GraphQL traffic and WebSocket frames, then tracing the upload pipeline against the GraphQL Soup create paths and `drive-data-source.ts`.

## Prevention

Added unit tests in `apps/web/src/lib/service-clients/service-storage/util/upload-native.test.ts` covering Soup and folder query refreshes for completed document uploads, completed and partially completed folder uploads, failed and unknown outcomes, and session-generation transitions mid-upload (including during zip PUT). Updated `apps/web/src/features/drive-view/queries/drive-data-source.test.ts` to assert that no `insertFilter` blocks cache-verified document inserts.

## Prior art

- [#12766](https://github.com/macro-inc/macro/pull/12766): removed legacy `refetchSoupEntity` calls in `handleFileUpload.ts` while migrating Soup reads to GraphQL without adding `{ ownTouch: true, refreshGraphql: true }`.
- [#6889](https://github.com/macro-inc/macro/pull/6889): introduced `driveInsertFilter` at module scope for REST Soup inserts that omitted attachment status.
- [#10645](https://github.com/macro-inc/macro/pull/10645) `postmortems/2026/2026-11-13-pr10645-show-a-sent-folder-in-tabs-that-were-already-open.md`: established resumed folder-upload tracking across tabs through `settleFolderUpload`.
