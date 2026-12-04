---
pr: 3909
title: "fix(search): match channel find-bar multi-word queries as exact phrase"
date: 2026-06-09
area: "search"
crates: []
paths:
  - "js/app/packages/channel/Channel/create-channel-find-bar.ts"
  - "rust/cloud-storage/search_service/src/api/search/channel.rs"
severity: user-facing
source: backfilled
---

# fix(search): match channel find-bar multi-word queries as exact phrase

[#3909](https://github.com/macro-inc/macro/pull/3909), merged 2026-06-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The channel find bar dropped query terms shorter than 3 chars (e.g. `to` in `need to`), so multi-word queries containing a short word returned no results. `match_type: exact` now treats the query as a single phrase instead of whitespace-splitting it, and the find bar sends `exact` for multi-word input and `partial` (prefix) for a single word.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
