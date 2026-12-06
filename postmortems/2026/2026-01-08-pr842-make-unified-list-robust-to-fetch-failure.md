---
pr: 842
title: "fix: make unified list robust to fetch failure"
date: 2026-01-08
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/UnifiedInfiniteList.tsx"
severity: user-facing
source: enriched
---

# fix: make unified list robust to fetch failure

[#842](https://github.com/macro-inc/macro/pull/842), merged 2026-01-08.

## Symptom

If a follow-up page request failed, the unified list could hide data from pages it had
already loaded.

## Root cause

`createUnifiedInfiniteList` required an enabled query to be in `isSuccess` before
reading its data. A failed next-page request changed that status even when earlier pages
were cached.

## Fix

`js/app/packages/macro-entity/src/components/UnifiedInfiniteList.tsx` reads available
data for enabled queries regardless of success status. A reactive effect reports errors
and uses distinct messages for initial fetch and next-page failures.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
