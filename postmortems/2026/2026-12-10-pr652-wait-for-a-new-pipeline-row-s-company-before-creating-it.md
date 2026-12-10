---
pr: 652
title: "fix(crm): wait for a new pipeline row's Company before creating it"
date: 2026-12-10
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/database/primitives/draft-rows.test.ts"
  - "apps/web/src/features/database/primitives/draft-rows.ts"
  - "apps/web/src/features/database/primitives/table-controller.ts"
  - "apps/web/src/features/database/views/database-records-view.test.tsx"
  - "apps/web/src/features/database/views/database-records-view.tsx"
  - "apps/web/tests/functional/database-required-column.spec.ts"
  - "apps/web/tests/functional/database-required-column/fixture.tsx"
  - "apps/web/tests/functional/database-required-column/index.html"
  - "apps/web/tests/functional/vite.config.ts"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/databases.md"
  - "postmortems/2026/2026-12-10-pr652-wait-for-a-new-pipeline-row-s-company-before-creating-it.md"
severity: user-facing
source: written
---

# fix(crm): wait for a new pipeline row's Company before creating it

[#652](https://github.com/macro-inc/macro-internal/pull/652).

## Symptom

In a company pipeline's table, picking an Owner or typing Notes in the empty row showed "Could not save new record. "Company" requires a value" with a Retry that could never succeed. People pipelines did the same with their Person column.

## Root cause

The table's empty row creates its record on the first value typed. A pipeline's record column is non-nullable, and the server refuses any insert without it, but the draft row never looked at whether a column needs a value, so it sent the create before the Company was there.

## Fix

A new row waits until every visible, editable column that needs a value and has no default has one. Its values stay in the row undimmed, the missing cell reads "Required", and the record is created once with everything typed. While it waits the row holds the page like an unsaved edit (no automatic reload, and a reload or close asks first). A row emptied before it is created goes once focus moves to another row, and a failed create whose row waits again is dismissed. Review found three problems in earlier versions, all fixed before merge: an unsaved waiting row could be lost to an automatic reload, putting an emptied row back as the blank row removed a row that had focus or was being clicked, and dropping an emptied row when focus left the table removed it while its own Stage picker was open.

## How it was found

Walking #635 on dev: picking an Owner in a company pipeline's empty row showed the refusal.

## Prevention

Unit tests cover the wait, the page hold, the emptied row and the stale failure, and a view test picks the Company through an entity picker and checks nothing is sent before it, nothing is dimmed and the cell reads Required. Another view test empties waiting rows and checks focus stays in the row it was in or moved to. A browser spec checks the same on desktop and a phone. Each fails on the code before this fix, and removing the hold, the emptied-row drop or the failure dismissal each fails its own test.

## Prior art

- macro-inc/macro#7708 (non-nullable database columns): added the server refusal; the draft row was never taught about it.
- macro-inc/macro#8850 (pipeline stage requirements): checks required fields on the pipeline's decorated columns, which this uses too.
- macro-inc/macro#14950 (reject read-only fields in stage requirements): a read-only column can't be filled, so it is not waited for.
- macro-inc/macro#7994 (open drafts immediately and avoid refresh races): the draft-create timing this builds on.
