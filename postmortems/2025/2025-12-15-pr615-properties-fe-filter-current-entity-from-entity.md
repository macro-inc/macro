---
pr: 615
title: "fix [properties-fe] - filter current entity from entity selection list"
date: 2025-12-15
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/component/Properties/component/modal/shared/PropertyEntitySelector.tsx"
severity: user-facing
source: enriched
---

# fix [properties-fe] - filter current entity from entity selection list

[#615](https://github.com/macro-inc/macro/pull/615), merged 2025-12-15.

## Symptom

The entity property picker let users select the current entity, including making a task its own parent.

## Root cause

In `PropertyEntitySelector.tsx`, the local and server result filters did not exclude entries matching the current block ID and entity type.

## Fix

Read the block ID and entity type from context and exclude that pair from search, default results, and server email results. Apply the filter before limiting the default list.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
