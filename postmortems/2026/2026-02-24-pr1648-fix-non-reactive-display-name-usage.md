---
pr: 1648
title: "fix(entity): fix non-reactive display name usage"
date: 2026-02-24
area: "entity"
crates: []
paths:
  - "js/app/packages/entity/src/components/DisplayName.tsx"
severity: user-facing
source: enriched
---

# fix(entity): fix non-reactive display name usage

[#1648](https://github.com/macro-inc/macro/pull/1648), merged 2026-02-24.

## Symptom

The rendered display name could stay stale after the component received a different ID.

## Root cause

`DisplayName.tsx` called `useDisplayNameParts(tryMacroId(props.id))` before the reactive computation.

## Fix

`DisplayName.tsx` reads `props.id` inside the computation that renders the name. The display-name lookup now reruns when the ID changes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
