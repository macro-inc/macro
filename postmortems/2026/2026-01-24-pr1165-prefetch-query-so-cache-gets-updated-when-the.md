---
pr: 1165
title: "fix: prefetch query so cache gets updated when the channel name is needed"
date: 2026-01-24
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/EntityModal/RenameView.tsx"
severity: user-facing
source: backfilled
---

# fix: prefetch query so cache gets updated when the channel name is needed

[#1165](https://github.com/macro-inc/macro/pull/1165), merged 2026-01-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

even though https://github.com/macro-inc/macro/pull/1164 ensured that the channel name got updated in the top bar by removing the query invalidation, if you went back into soup and then clicked the channel again the subsequent GET channel/id call would return stale data. now we prefetch the query so the cache is fresh. this is still a workaround until backeng gets fixed tbf

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
