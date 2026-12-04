---
pr: 13089
title: "fix(search): show keyboard focus on Search further"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/search-further.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/search-further.tsx"
severity: user-facing
source: enriched
---

# fix(search): show keyboard focus on Search further

[#13089](https://github.com/macro-inc/macro/pull/13089), merged 2026-12-02.

## Symptom

Tabbing to Search further produced no visible focus indicator.

## Root cause

The shared button's focus text color matched its resting color.

## Fix

Add `focus-visible:bg-list-hover` to the button in `apps/web/src/features/next-soup/soup-view/search-further.tsx`. Keyboard focus now changes the row background.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/features/next-soup/soup-view/search-further.test.tsx`.

## Prior art

- [#13015](https://github.com/macro-inc/macro/pull/13015): added the Search further row.
