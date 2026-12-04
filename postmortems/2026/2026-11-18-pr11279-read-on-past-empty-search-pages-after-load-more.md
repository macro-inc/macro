---
pr: 11279
title: "fix(email): read on past empty search pages after Load More"
date: 2026-11-18
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/queries/advance-empty-alias-pages.test.ts"
  - "apps/web/src/features/email-view/queries/advance-empty-alias-pages.ts"
  - "apps/web/src/features/email-view/queries/advance-empty-pages.test.ts"
  - "apps/web/src/features/email-view/queries/advance-empty-pages.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.test.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.ts"
  - "apps/web/src/features/email-view/queries/use-reminder-email-source.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): read on past empty search pages after Load More

[#11279](https://github.com/macro-inc/macro/pull/11279), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Archived search already asks the search service for done threads only: #11050 sends `done: true`, and the service checks each page of index hits against thread state in Postgres. The service checks at most `MAX_EMAIL_STATE_ROUNDS` index pages per request, though. When a query matches many inbox threads and few archived ones, a request comes back with no hits and a next cursor. On dev, an Archived search for a common term showed its first three rows in about a second, but the next two Load More clicks each sent a request and added nothing.

## Fix

- Load More now reads on through pages that add no row, as a search's first page already did, until a row appears, results end, an error occurs, or the view changes.
- Both the first-page read-on (previously unlimited) and each Load More stop after `MAX_PAGES_PER_LOAD` (5) pages, so one click sends at most five search requests. A load that stops there without a row keeps Load More, labelled "No matches in the next pages. Search further"; clicking it reads five more.
- The helper is renamed from `advanceEmptyAliasPages` to `advanceEmptyPages`. The same pages come back empty for alias and saved-view membership and for client-side facets, so this change covers those too. The Reminders list uses the same helper, so its alias Load More behaves the same way.
- A load ends as soon as a row it hadn't shown appears, compared by thread id. Each visit to a search, and each new set of favorite ids on Favorites, gets its own page budget. One request runs at a time: a Load More during a read-on waits for the page already being fetched.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/queries/advance-empty-alias-pages.test.ts`
- `apps/web/src/features/email-view/queries/advance-empty-pages.test.ts`
- `apps/web/src/features/email-view/queries/use-email-query.test.ts`

## Prior art

_not recorded_
