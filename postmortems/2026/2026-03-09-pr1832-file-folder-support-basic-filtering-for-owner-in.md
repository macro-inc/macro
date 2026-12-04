---
pr: 1832
title: "fix: file-folder support + basic filtering for owner in file-folder"
date: 2026-03-09
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/create-search-state.ts"
severity: user-facing
source: backfilled
---

# fix: file-folder support + basic filtering for owner in file-folder

[#1832](https://github.com/macro-inc/macro/pull/1832), merged 2026-03-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

a teammate to fix future type mismatches with enum support. this is a very basic fix to get files/folders working but doesn't narrow down to the specific file or folder index type, which will be a TODO. also i just pass all the filters from soup anyway since the include array will filter out the garbage UUIDs anyways and the previous logic we had wasn't doing anything. This means that as of now the only sub-filters we have working correctly are owned by me/shared with me for docs/folders. beyond that we need to add backend support, particularly at the opensearch index level so we can paginate correctly. otherwise we'd have to resort to iterating through a list of irrelevant items to filter out the valid ones.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
