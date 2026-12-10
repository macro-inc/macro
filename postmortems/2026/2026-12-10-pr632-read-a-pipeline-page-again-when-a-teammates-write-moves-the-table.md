---
pr: 632
title: "fix(crm): read a pipeline page again when a teammate's write moves the table"
date: 2026-12-10
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/queries/pipeline-data.test.tsx"
  - "apps/web/src/features/crm/queries/pipeline-data.ts"
  - "postmortems/2026/2026-12-10-pr632-read-a-pipeline-page-again-when-a-teammates-write-moves-the-table.md"
severity: user-facing
source: written
---

# fix(crm): read a pipeline page again when a teammate's write moves the table

[#632](https://github.com/macro-inc/macro-internal/pull/632).

## Symptom

A pipeline said "The latest data could not be refreshed." when someone else saved a change to it while it refreshed. Retry worked and nothing was lost.

## Root cause

A refresh reads a rows page, then maps it through the table at the page's version. When a write landed between the two reads, the page came back at version N and the table at N+1. `tableAt` accepted only a table at exactly the page's version, so the newer table failed the read, the same as a table older than the page.

## Fix

A table newer than the page marks the page as moved, and the page is read again at the newer version, up to three reads in all; a cached table already newer than the page skips the table fetch. A table older than the page still fails, and running out of reads fails as before, with a warning that names the pipeline and the read count.

## How it was found

Found while tracing the false refresh warnings of #628: the dev traces showed refreshes failing with no failed request, and reading `tableAt` showed the version check that rejects a newer table.

## Prevention

Unit tests read a page whose table moves on between the reads (it is read again at the newer version) and a page that stays behind a moving table (the read fails after three page reads and no extra table fetch). Both fail without the fix.

## Prior art

- #598 (keep pipeline rows on screen while a new sort loads): introduced `tableAt`, the version-aware mapping this extends.
- #628 (keep a pipeline edit until it is saved or shown as failed): another cause of the same false warning, from cancelled polls.
- #7765 (keep cell previews mounted across unchanged polls): column identity across reads, which a re-read keeps.
- #7994 (open drafts immediately and avoid refresh races): an older failure overriding a newer success in the same refresh path.
