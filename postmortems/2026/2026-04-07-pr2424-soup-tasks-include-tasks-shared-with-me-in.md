---
pr: 2424
title: "fix[soup:tasks]: include tasks shared with me in Assigned view"
date: 2026-04-07
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/soup-filter-presets.ts"
severity: user-facing
source: enriched
---

# fix[soup:tasks]: include tasks shared with me in Assigned view

[#2424](https://github.com/macro-inc/macro/pull/2424), merged 2026-04-07.

## Symptom

Tasks assigned to the current user but owned by someone else were missing from the Assigned view.

## Root cause

The Assigned preset in `soup-filter-presets.ts` filtered by document owner, which can differ from the assignee.

## Fix

Query the task assignees property for the current user and the status property for not-started, in-progress and in-review tasks. Retain the client-side filtering used by search.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2168](https://github.com/macro-inc/macro/pull/2168): Earlier change to task status filtering in the default tabs.
