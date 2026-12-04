---
pr: 605
title: "fix: no infinite soup search for query misses"
date: 2025-12-15
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/UnifiedListView.tsx"
  - "js/app/packages/core/email-link/index.ts"
  - "js/app/packages/macro-entity/src/components/Provider.tsx"
  - "js/app/packages/macro-entity/src/components/UnifiedInfiniteList.tsx"
  - "js/app/packages/macro-entity/src/queries/dss.ts"
severity: user-facing
source: backfilled
---

# fix: no infinite soup search for query misses

[#605](https://github.com/macro-inc/macro/pull/605), merged 2025-12-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

before, a search miss would cause us to keep hitting the soup endpoint for every single dss item, including *emails*, which ends up being dozens/hundreds of soup calls...every time.

searching on soup + using search service requires some careful consideration. notably, we want to able to fuzzy over what we have locally. we also want to be able to fetch more data from soup to get more search results. however, there's a cost to doing this with emails since there are so many. what this pr does:

- enables emails in soup as a search source when it's not a valid search term (less than 3 chars) but prevents fetching more data if emails are also being fetched
- searches over dss soup non-email items when there's a search miss, fetching more data if more pages are needed
- uses these cached sources on subsequent search queries. i bump the stale time to 1 min so that when i clear the search and search the same term again i don't repeat the soup calls. in my dev macro that equates to around 10 soup calls for a non-exhaustive search over all non-email/non-channel items. the previous stale time was 5 seconds which would mean we would iterate over all dss items for every new search miss effectively. NOTE: THIS MAY HAVE SOME UNINTENDED CONSEQUENCES if the query is not invalidated when we need new data. i think it's fine though?

i think what we'll eventually want to do though, is separate a cached data source from our fetch more. since the search source should be relatively stable, we don't fetch more to keep getting more backend data every time when we already have a cached search source. having the search data fetch very tightly linked to the request body/search term state and response outcomes makes it difficult to reason about/keep the list stable

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
