---
pr: 482
title: "fix(drive): scope local search matches via attachment cache projections"
date: 2026-12-09
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/drive-view.tsx"
  - "apps/web/src/features/drive-view/queries/drive-data-source.test.ts"
  - "apps/web/src/features/drive-view/queries/drive-data-source.ts"
  - "postmortems/2026/2026-12-09-pr482-scope-local-search-matches-via-attachment-cache-projections.md"
severity: user-facing
source: written
---

# fix(drive): scope local search matches via attachment cache projections

[#482](https://github.com/macro-inc/macro-internal/pull/482).

## Symptom

After switching Drive's Files/Source filter between default files and Email
attachments without reloading, searching in Drive showed cached documents from
the other list even though `/dss/search` returned none.

## Root cause

`DocumentEntity` carries no attachment flag, and `QuickAccessSource` indexes
cached `GraphqlSoupDocument` records across both regular files and email
attachments. To scope local fuzzy search matches when `scope !== 'all'`,
`createDriveDataSource` built a feature-local `admittedDocuments` set from
`queryData()?.entities`. However, `useSoupItemsQuery` disables `query` whenever
`selection().search.trim()` is non-empty (and keeps previous data across
in-flight transitions while `isPlaceholderData` returns `false`), so switching
scopes while searching or before a new list page landed left `query.data`
holding the previous scope's documents and admitted them into local search.

## Fix

Removed the list-derived `admittedDocuments` set and evaluated up to 64
fuzzy-matched local document UUIDs against the GraphQL cache's
`isEmailAttachment` predicate projection via `host.entityFilter`
(`priority: 'typed-search'`, seeded with balanced `id` literals for exact-fact
index seeks). Retained keys lacking complete attachment projection facts (such
as an attachment opened from Mail before list or background-sync supplements
arrive) are excluded, scoped local matches clear immediately on scope or
cache-generation changes, and `All files` (`scope === 'all'`) continues
admitting both kinds without a cache read.

## How it was found

Reproduced during Drive filter and search testing after email attachment
filtering shipped on the server, then confirmed on a local stack across scope
switches and Mail attachment viewer flows.

## Prevention

Added unit tests in
`apps/web/src/features/drive-view/queries/drive-data-source.test.ts` covering
scope transitions between `default`, `attachments`, and `all` with stale
`query.data` pages, Mail-seeded incomplete attachment projections,
`document`/`note` bucket invalidations, and `N`/`2N` call-site bounds.

## Prior art

- [macro#3776](https://github.com/macro-inc/macro/pull/3776): document tab
  presets omitted `isEmailAttachment: false`, letting email attachments appear
  in Documents views.
- [macro#6662](https://github.com/macro-inc/macro/pull/6662): introduced
  `createDriveDataSource` with the REST-era `admittedDocuments` set built from
  `queryData()?.entities`.
- [macro#6879](https://github.com/macro-inc/macro/pull/6879): seeded folder
  contents from the local predicate index while preserving server-owned rows.
- [macro#10985](https://github.com/macro-inc/macro/pull/10985): indexed
  `is_email_attachment` in OpenSearch so `/dss/search` filters email
  attachments on the server.
