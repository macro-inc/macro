---
pr: 3534
title: "fix(soup): clear stale group-by when switching views within a split"
date: 2026-05-26
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): clear stale group-by when switching views within a split

[#3534](https://github.com/macro-inc/macro/pull/3534), merged 2026-05-26.

## Symptom

Switching from Inbox to Tasks and back within a split could leave the Inbox grouped using the Tasks setting.

## Root cause

In `soup-view.tsx`, a duplicate view disabled persistence, and the fallback reset the split's shared grouping only if `initialGroupBy` was truthy.

## Fix

The fallback now resets the active grouping even when the view's initial grouping is undefined. It also clears the previous collapse state in the same batch.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
