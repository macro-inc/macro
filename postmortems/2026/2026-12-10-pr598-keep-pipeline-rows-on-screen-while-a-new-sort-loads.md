---
pr: 598
title: "fix(crm): keep pipeline rows on screen while a new sort loads"
date: 2026-12-10
area: "crm"
crates:
  - "apps/web"
  - "apps/docs"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/pipeline-adapter.tsx"
  - "apps/web/src/features/crm/queries/keys.ts"
  - "apps/web/src/features/crm/queries/pipeline-data.test.tsx"
  - "apps/web/src/features/crm/queries/pipeline-data.ts"
  - "apps/web/src/features/database/queries/api-source.ts"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr598-keep-pipeline-rows-on-screen-while-a-new-sort-loads.md"
severity: user-facing
source: written
---

# fix(crm): keep pipeline rows on screen while a new sort loads

[#598](https://github.com/macro-inc/macro-internal/pull/598), opened 2026-12-10.

## Symptom

Changing a pipeline table's sort or filter to one it had not read yet blanked
the table. An empty frame came first, then the loading skeleton, and the grid
came back scrolled to the first column. Going back to an order read in the last
few minutes was instant, so it looked random. On dev, the skeleton showed for
about half a second per change.

## Root cause

The shared database source's rows query (`features/database/queries/api-source.ts`)
is keyed by the view's sort and filter and had no placeholder data. A new key
made the query pending, and the records view's loading branch swapped the
mounted grid for its skeleton, which lost the grid's horizontal scroll. The empty
frame was the skeleton during its 150 ms reveal delay. The wait was mostly
CRM's transport: `createPipelineApi.readRows` read the whole pipeline table
before every rows page, only to check that the page's version matched. That
read took 350-450 ms, the rows read 70-80 ms.

## Fix

The rows query keeps the previous rows as placeholder data, the way Macro
database tables keep their last read across a statement change. The records
view keeps the grid and its scroll position and shows its refreshing state. A
rows page now maps through the table the editor already read when the versions
match. It reads the table again only when the page is newer, since every write
moves the table version. The editor's own table read still reads afresh, so a
read that started before the user's column edit cannot bring the old columns
back. Each sort or filter change is traced under a keyed
`crm.pipeline.records` flow.

## How it was found

Reported against a pipeline table. A dev recording showed the skeleton, then
the grid scrolled to the first column. A request log showed the table and rows
reads running in sequence for each sort change.

## Prevention

`pipeline-data.test.tsx` changes the sort of a loaded table while the rows
read is held. It asserts the source never reports loading, the old rows stay
until the new order lands, and the sort reads no table. A third case checks
that the editor's table read does not join an older read in flight. The first
two fail without the fix, and the third fails on the PR's first commit.

## Prior art

- [#9756](https://github.com/macro-inc/macro/pull/9756)
  `postmortems/2026/2026-11-12-pr9756-show-cached-rows-when-a-refresh-races-the-opening.md`:
  a Macro database showed its skeleton on open when a refresh pre-empted the
  cached rows. Loading means "no rows to show", not "a query is pending".
- [#4079](https://github.com/macro-inc/macro/pull/4079)
  `postmortems/2026/2026-06-15-pr4079-groups-initialized-with-placeholder-data-causes.md`
  and [#482](https://github.com/macro-inc/macro-internal/pull/482)
  `postmortems/2026/2026-12-09-pr482-scope-local-search-matches-via-attachment-cache-projections.md`:
  previous data kept across a key change was read as the new key's. Here the
  write overlay, pruning and failure branch were checked against placeholder
  rows, and a failed new read still drops them.
