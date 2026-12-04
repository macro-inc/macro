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
source: enriched
---

# fix: no infinite soup search for query misses

[#605](https://github.com/macro-inc/macro/pull/605), merged 2025-12-15.

## Symptom

A search miss in the unified list could make dozens or hundreds of calls to the soup endpoint while paging through items, including email.

## Root cause

`UnifiedListView.tsx` allowed the soup source to include email during search and `fetchMoreData` in `UnifiedInfiniteList.tsx` kept paging. The soup cache became stale after five seconds.

## Fix

Use cached email data for short terms and suppress fetch-more when a search includes all emails. For valid terms, exclude email from soup while allowing more non-email data to be fetched for fuzzy matching. Increase the soup cache stale time to one minute in `Provider.tsx` and propagate the fetch abort signal in `queries/dss.ts`.

## How it was found

The PR body documents the repeated calls on search misses in the dev environment.

## Prevention

No new regression test added.

## Prior art

None found.
