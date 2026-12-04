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
source: backfilled
---

# fix(search): show keyboard focus on Search further

[#13089](https://github.com/macro-inc/macro/pull/13089), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Tabbing to **No matches in the next pages. Search further** in the Search view left it looking exactly as it does unfocused, because the shared Button's only `focus-visible` style sets the text to the colour it already has. The button now marks keyboard focus with the list-hover background, as the **Show more chats** row in the same list does. The shared Button's focus ring is left to its own app-wide fix.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/search-further.test.tsx`

## Prior art

_not recorded_
