---
pr: 1155
title: "fix(crm): show loading when a record opens again after it was unavailable"
date: 2026-12-12
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/crm/queries/record-ready-gate.ts"
  - "apps/web/src/features/crm/queries/companies.ts"
  - "apps/web/src/features/crm/queries/contacts.ts"
  - "apps/web/src/features/crm/queries/record-detail-query.test.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: written
---

# fix(crm): show loading when a record opens again after it was unavailable

## Symptom

A teammate opened a company that was private to someone else and saw it was
unavailable. After the owner made it Team again, the teammate reopened it and
saw "This company couldn't be loaded" for several seconds before the company
appeared. The same happened for a person.

## Root cause

The failed read outlived its view in the TanStack cache (garbage collection
waits ten minutes). When a new view mounted on the same key, TanStack started
a new read but kept the query's `status: 'error'` and its error until that read
answered: `fetchState` resets status to pending only when the query has no data,
and a record that was readable before keeps its last snapshot. The view's
failure gate (`query.isError` with no record shown) therefore rendered the old
failure for the whole read, 4 to 8 seconds on dev.

`hasRecordData` hides a snapshot an access error rejected by keying it in a
WeakMap. Views pass solid-query's store proxy while the cache holds the raw
object, so a lookup from the cache's side missed a snapshot the view had
rejected.

## Fix

`readFailedRecordAgainOnOpen` runs before the company and contact queries. If
the cached state for the record's key is an error the view would show as a
failure, it resets the query, so the view opens on loading as on a first open.
A transient error that still shows the last good snapshot is kept. The guard
runs when the key's hash changes, not on every rerun of the id accessor, so a
contact refetch does not reset its hidden parent company. Rejected snapshots
are keyed by the raw object (`$RAW`), so the view and the cache agree.

## How it was found

A dev walk of private records (sharing a company back to Team) reopened the
company as the teammate and recorded the failure screen before the record.
An independent review of the first version found the proxy and accessor
issues; both have regression tests.

## Prevention

`record-detail-query.test.ts` covers reopening a company and a person over an
earlier unavailable answer, reopening after an unavailable answer followed by a
transient one, a transient failure kept on reopen, and an id accessor that
reruns without changing the key.

## Prior art

- #280 added the record failure gate and `record-ready-gate.ts`. It decides
  what a failed read shows, not what a later mount shows first.
- #526 reads an open record again when its split comes forward; that re-read is
  silent and leaves a retained error on screen until it answers.
- #574 shares a refusal re-read across a record's tabs and notes that `isError`
  sticks while data exists, the TanStack behaviour behind this bug.
- #601 reads reopened person cards again with `refetchOnMount: 'always'`, which
  refreshes data but does not clear a retained error first.
