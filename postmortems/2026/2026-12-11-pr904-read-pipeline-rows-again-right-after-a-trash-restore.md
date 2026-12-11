---
pr: 904
title: "fix(crm): read pipeline rows again right after a Trash restore"
date: 2026-12-11
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/queries/mailbox-removal.ts"
  - "apps/web/src/features/crm/queries/mailbox-removal.test.ts"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-11-pr904-read-pipeline-rows-again-right-after-a-trash-restore.md"
severity: user-facing
source: written
---

# fix(crm): read pipeline rows again right after a Trash restore

[#904](https://github.com/macro-inc/macro-internal/pull/904).

## Symptom

After a company was restored from the CRM Trash, its row in a pipeline came back with its name but a blank Last Interaction. On dev the blank lasted about 11 s after returning to the pipeline, long enough that it looked stuck until a reload.

## Root cause

The refresh shared by mailbox removal and Trash restore (`refreshAfterRemoval`) read the Trash, the records, address lookups and lists again, but never pipeline rows. Pipeline rows had been read while the company was in the Trash, and the server had by then stopped computing its Last Interaction. Only the pipeline's own poll replaced them: up to 5 s for the tick plus the read, which took 1 to 13 s on dev.

## Fix

`refreshAfterRemoval` now calls `invalidatePipelineRecordQueries` with the records it changed and `sortedRowsOnly = false`, as archive and unarchive already do. An open pipeline re-reads its row pages, unsorted ones included, at once. A pipeline opened later re-reads on mount, and the records' names in pipelines are read again.

## How it was found

Found while walking the CRM Delete on dev. A company was deleted from its own row in a private pipeline and restored from the Trash; its row came back blank. A later timed repro showed the poll fills the cell about 11 s after returning.

## Prevention

`mailbox-removal.test.ts` restores a company with an unsorted pipeline row page and the company's and another company's pipeline previews cached. It expects the rows and the restored company's preview to be read again and the other preview left alone. It fails on main.

## Prior art

- #727: archive and restore refresh pipeline and property caches as an explicit step, so every new refresh path needs the pipeline step too.
- #591: an archive refresh missed the open Team tab, so check each open reader per key family, not only the invalidations.
- #724 and #632: pipeline data stays current only through the 5 s poll, and a version-mismatched page refresh is read again.
