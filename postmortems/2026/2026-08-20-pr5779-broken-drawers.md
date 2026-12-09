---
pr: 5779
title: "fix(mobile): broken drawers"
date: 2026-08-20
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitFileMenu.tsx"
  - "apps/web/src/features/block-calendar/components/SelectedEventDetails.tsx"
  - "apps/web/src/features/next-soup/soup-view/SoupEntityActionDrawer.tsx"
severity: user-facing
source: enriched
---

# fix(mobile): broken drawers

[#5779](https://github.com/macro-inc/macro/pull/5779), merged 2026-08-20.

## Symptom

Scrollable mobile drawers collapsed to minimum height.

## Root cause

The drawer scroll wrappers had received `flex-1`, which used a zero basis for their sizing.

## Fix

The wrappers in `SplitFileMenu.tsx`, `SelectedEventDetails.tsx`, and `SoupEntityActionDrawer.tsx` use `flex-auto`. They retain content-based sizing while remaining scrollable.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#5751](https://github.com/macro-inc/macro/pull/5751): Introduced the mobile drawer scroll wrappers with the problematic sizing.
