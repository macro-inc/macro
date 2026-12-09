---
pr: 3877
title: "fix(github): better pr task skeleton lazy loading"
date: 2026-06-09
area: "github"
crates: []
paths:
  - "js/app/packages/queries/storage/github-pull-requests.test.ts"
  - "js/app/packages/queries/storage/github-pull-requests.ts"
severity: user-facing
source: enriched
---

# fix(github): better pr task skeleton lazy loading

[#3877](https://github.com/macro-inc/macro/pull/3877), merged 2026-06-09.

## Symptom

Pull-request details in the task UI could stay behind the loading skeleton while further enrichment ran.

## Root cause

In `queries/storage/github-pull-requests.ts`, the query did not expose intermediate storage-enriched data while waiting for auth enrichment.

## Fix

The fetcher can emit an initial response, and the query hook writes it into the cache with `setQueryData`. The full fetch continues to supply the final enriched result.

## How it was found

_not recorded_

## Prevention

`queries/storage/github-pull-requests.test.ts` checks that storage-enriched records are emitted before auth enrichment resolves and that shallow records are withheld.

## Prior art

None found.
