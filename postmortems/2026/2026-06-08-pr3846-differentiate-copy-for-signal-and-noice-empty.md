---
pr: 3846
title: "fix(empty states): differentiate copy for signal and noice empty states"
date: 2026-06-08
area: "empty states"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/empty-states.tsx"
severity: user-facing
source: enriched
---

# fix(empty states): differentiate copy for signal and noice empty states

[#3846](https://github.com/macro-inc/macro/pull/3846), merged 2026-06-08.

## Symptom

Empty Inbox Signal, Noise, and All tabs showed the same message about important items.

## Root cause

The inbox branch in `empty-states.tsx` rendered fixed copy regardless of the active filter.

## Fix

`EmptyState` chooses title and description for the active inbox tab. The text describes the items expected in Signal, Noise, or All.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
