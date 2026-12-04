---
pr: 1832
title: "fix: file-folder support + basic filtering for owner in file-folder"
date: 2026-03-09
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/create-search-state.ts"
severity: user-facing
source: enriched
---

# fix: file-folder support + basic filtering for owner in file-folder

[#1832](https://github.com/macro-inc/macro/pull/1832), merged 2026-03-09.

## Symptom

The Files and Folders search filter did not include both documents and projects. Owner filters were lost in the request.

## Root cause

In `create-search-state.ts`, the include mapping still handled the old `file` identifier and the request discarded filter objects based on a subset of fields.

## Fix

Map `file-folder` to both `documents` and `projects` and derive the file types from that filter. Pass the Soup filter objects through so ownership terms reach the included search indexes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1553](https://github.com/macro-inc/macro/pull/1553): It corrected an earlier missing project branch when mapping Soup filters.
