---
pr: 628
title: "fix(crm): keep a pipeline edit until it is saved or shown as failed"
date: 2026-12-10
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/docs/product/databases.mdx"
  - "apps/web/src/features/crm/pipeline-adapter.tsx"
  - "apps/web/src/features/crm/primitives/pipeline-poll.ts"
  - "apps/web/src/features/crm/queries/pipeline-data.test.tsx"
  - "apps/web/src/features/database/primitives/database-controller.test.ts"
  - "apps/web/src/features/database/primitives/database-controller.ts"
  - "apps/web/src/features/database/primitives/table-controller.test.ts"
  - "apps/web/src/features/database/primitives/table-controller.ts"
  - "apps/web/src/features/database/queries/api-source.ts"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr628-keep-a-pipeline-edit-until-it-is-saved-or-shown-as-failed.md"
severity: user-facing
source: written
---

# fix(crm): keep a pipeline edit until it is saved or shown as failed

[#628](https://github.com/macro-inc/macro-internal/pull/628).

## Symptom

In a new pipeline on dev, a Stage edit showed its value in the cell but was never saved, and a reload showed the cell empty. The same session showed "The latest data could not be refreshed." twice, with rows reads answering 500 and 503 and no service error logs.

## Root cause

The pipeline polled its rows every 5 s with an invalidation that cancels the read in flight. The cancel never aborted the request, so on a slow service reads stacked up (about 13 at once on one pipeline, each 17–49 s). Each rows read holds a share lock on the pipeline row and a pooled connection for the whole read, so the cell write waited on its exclusive lock and was refused as contended (503) after 35 s. Rows reads that waited on the pool or overran the activity-projection budget answered 500. While the write was out, the table showed the new value with no pending mark, and nothing held the page: a reload, or the app's automatic reload into a build deployed mid-session, dropped the edit unseen. A failed edit's notice could also be lost to an automatic reload. Two cancellations in a row turned a save's own refresh into a CancelledError, which showed the refresh warning without any failed request.

## Fix

The poll skips a turn while any read under the editor's key is out (table, listed rows, or the separately read edited row) or while one of the pipeline's writes is in flight. The shared table controller holds automatic reloads and adds a `beforeunload` prompt from the moment a save is queued until its write is answered, and keeps automatic reloads held while a failure notice shows. The row write's request now starts in the save's trace context, which an await for pending column creations had dropped.

## How it was found

A dev walk reported the lost edit. Browser traces showed the cell save failing after 35 s; the matching service trace showed the 503 after a 20 s wait on the pipeline write lock. Service spans showed rows reads starting every 5 s and overlapping on the same pipeline. A unit repro with the real pipeline API and shared source showed polls stacking reads and a failed after-write refresh; a browser test page with slow fake storage compared the old and new polls and checked the unload prompt, the failure notice and Retry.

## Prevention

Unit tests check that no read starts while a save's read or an edited row's read is out or a pipeline write is in flight, that the page holds reloads and asks before unload until a queued or sent edit is answered, that a failed edit keeps automatic reloads held until dismissed, and that the row write's request is a child of the save span. Each fails without its fix.

## Prior art

- #14365 (hold automatic reloads while a message is sending): the same reload hold, used here for table edits.
- #613 (send an archive at once and keep it alive through a reload): a CRM write lost on reload because it waited behind a read.
- #14755 (report busy pipeline view saves as retryable): the 503 contended path a refused cell write now reaches.
- #7994 (open drafts immediately and avoid refresh races): earlier false refresh warnings in the same table controller.
- #7765 (keep cell previews mounted across unchanged polls): the 5 s pipeline poll this changes.
