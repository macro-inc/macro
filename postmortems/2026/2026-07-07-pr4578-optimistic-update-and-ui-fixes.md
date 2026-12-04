---
pr: 4578
title: "fix(inbox): optimistic update and ui fixes"
date: 2026-07-07
area: "inbox"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/inbox/inbox-card-layouts.tsx"
  - "js/app/packages/core/types/index.ts"
  - "js/app/packages/queries/soup/normalized-cache/normalizer.ts"
  - "js/app/packages/queries/soup/normalized-cache/operations.ts"
severity: user-facing
source: backfilled
---

# fix(inbox): optimistic update and ui fixes

[#4578](https://github.com/macro-inc/macro/pull/4578), merged 2026-07-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Adds optimistic refetch, update, and insert for channel threads
- Fixes sender name for dms
- Changes to not hide seen thread items
- Adds hiding seen foreign entities
- Fixes empty state for preview area on other views

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
