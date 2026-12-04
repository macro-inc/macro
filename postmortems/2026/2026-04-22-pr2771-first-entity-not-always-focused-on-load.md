---
pr: 2771
title: "fix(soup): first entity not always focused on load"
date: 2026-04-22
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): first entity not always focused on load

[#2771](https://github.com/macro-inc/macro/pull/2771), merged 2026-04-22.

## Symptom

The first item in a Soup view sometimes did not receive focus on initial load.

## Root cause

`SoupViewList` in `soup-view.tsx` reran the initial focus effect on `rows` only. The rows could arrive before focus was enabled.

## Fix

`SoupViewList` adds `focusEffectsEnabled` and `moveInitialFocus` to the effect's dependencies. The existing initial-load guard still limits when focus is moved.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
