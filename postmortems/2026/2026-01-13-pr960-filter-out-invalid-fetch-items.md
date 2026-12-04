---
pr: 960
title: "fix: filter out invalid fetch items"
date: 2026-01-13
area: "repo"
crates: []
paths:
  - "js/app/packages/core/signal/preview.ts"
severity: user-facing
source: enriched
---

# fix: filter out invalid fetch items

[#960](https://github.com/macro-inc/macro/pull/960), merged 2026-01-13.

## Symptom

Preview requests could be queued with an empty entity ID.

## Root cause

`usePropertyEntityDisplay` could pass an empty ID, and the queue updater in `core/signal/preview.ts` appended every item without checking it.

## Fix

Filter out entries with no ID before appending to `previewFetchQueue`. Skip the queue update if that leaves no entries.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
