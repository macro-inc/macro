---
pr: 487
title: "fix(soup): show list error when grouped Soup response lacks bins"
date: 2026-12-09
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/database-sql/graphql-source.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-grouped-soup-live-query.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-grouped-soup-live-query.ts"
  - "apps/web/src/lib/queries/soup/graphql/grouped-items-offline.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/grouped-items.ts"
  - "apps/web/src/lib/queries/soup/graphql/grouped-local-projection.ts"
  - "apps/web/src/lib/queries/soup/graphql/grouped-page-evidence.ts"
  - "apps/web/src/lib/queries/soup/graphql/grouped-projection.ts"
  - "apps/web/src/lib/queries/soup/grouped/graphql-optimistic.ts"
  - "postmortems/2026/2026-12-09-pr487-show-list-error-when-grouped-soup-response-lacks.md"
severity: user-facing
source: written
---

# fix(soup): show list error when grouped Soup response lacks bins

[#487](https://github.com/macro-inc/macro-internal/pull/487).

## Symptom

Opening Tasks (`/app/tasks`, which defaults to grouped Soup by priority) could replace the entire application with the root error boundary screen (`Cannot read properties of undefined (reading 'bins')`) instead of rendering the task list's in-pane error state with `Try again`.

## Root cause

In `apps/web/src/lib/queries/soup/graphql/create-grouped-soup-live-query.ts`, `createUrqlQuery`'s `select` wrapped `data` without checking whether `data.user?.groupSoup?.bins` was present. When `GroupSoup` emitted a non-null `result.data` containing `user` without `groupSoup.bins` (such as a partial GraphQL response `{ data: { user: { id } }, errors: [...] }` before any `LiveQuery` existed in `normalizedCacheExchange`, an incomplete payload omitting `groupSoup`, or an in-place `LiveQuery` replacement stripping `groupSoup`), `QueryObserver` committed `data` to `query.data` and Solid synchronously evaluated `currentInitial()?.user.groupSoup.bins` inside a `createComputed` owned by the view tree, throwing an uncaught `TypeError` up to the app-wide `<ErrorBoundary>`. Sibling readers in `grouped-page-evidence.ts`, `grouped-projection.ts`, `grouped-local-projection.ts`, `grouped-items.ts`, `graphql-optimistic.ts`, and `database-sql/graphql-source.ts` likewise dereferenced `user.groupSoup.bins` unconditionally.

## Fix

Added `hasGroupedSoupBins` and `groupedSoupBins` in `grouped-local-projection.ts` and rejected `GroupSoup` initial responses and continuation pages lacking a `groupSoup.bins` array inside `createUrqlQuery` / `createUrqlInfiniteQuery` selection (`CombinedError`), where `urql-solid` catches selector errors and exposes them via `query.error` instead of throwing in the component tree. Guarded `currentInitial`, `hasPageData`, `createGraphqlGroupedSoupProjection`, `createGroupedPageEvidence`, `readGroupPage`, and `database-sql`'s `groupBins` so incomplete payloads never throw and never masquerade as an empty list, while `Try again` / continuation retry re-fetches from the network and recovers cleanly.

## How it was found

Observed during manual walkthrough testing on the dev web build and reproduced locally and on dev by returning partial or stripped `GroupSoup` responses via CDP `Fetch` interception and simulated incomplete cache hits.

## Prevention

Added regression unit tests in `grouped-items-offline.test.ts` (covering partial `GroupSoup` responses with GraphQL errors, stripped responses without errors, `groupSoup: null`, `LiveQuery.replace` stripping `groupSoup` in place, and recovery on `refresh()`) and in `create-grouped-soup-live-query.test.ts` (covering initial and subsequent continuation pages missing `groupSoup` and recovery on retry), all verified to fail with `Cannot read properties of undefined/null (reading 'bins')` prior to the fix.

## Prior art

- [macro#7697](https://github.com/macro-inc/macro/pull/7697) (`postmortems/2026/2026-10-07-pr7697-keep-graphql-soup-lists-when-a-page-lacks-its.md`) — flat `Soup` queries hit the equivalent crash (`Cannot read properties of undefined (reading 'items')`) when a page carried `data.user` without `data.user.soup`; fixed for flat `Soup` (`hasSoupPage`), leaving `GroupSoup` unguarded.
- [macro#8440](https://github.com/macro-inc/macro/pull/8440) (`postmortems/2026/2026-10-21-pr8440-guard-missing-grouped-query-data-during-startup.md`) — guarded `currentInitial()` when `query.data` was `undefined` at startup, but still assumed `user.groupSoup.bins` existed once `initial.data` was defined.
- [macro#7499](https://github.com/macro-inc/macro/pull/7499) (`postmortems/2026/2026-10-05-pr7499-preserve-cached-tasks-offline-and-unblock-startup.md`) — introduced `hasPageData` in `grouped-items.ts` to keep usable cached pages across transient network drops while surfacing server/GraphQL errors and uncached failures.
