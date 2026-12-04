---
pr: 2661
title: "fix(filters): clean up soup/search filters"
date: 2026-04-17
area: "filters"
crates: []
paths:
  - "js/app/packages/app/component/SoupChatInput.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/active-filter-chips.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
severity: user-facing
source: enriched
---

# fix(filters): clean up soup/search filters

[#2661](https://github.com/macro-inc/macro/pull/2661), merged 2026-04-17.

## Symptom

Soup could crash on mount if an entity preview was already open.

## Root cause

`SoupChatInputInner` attached focus listeners in `onMount` although its container only rendered when no preview was open.

## Fix

`SoupChatInput.tsx` moves listener and hotkey attachment to the container's ref callback. Cleanup removes the listeners from that element.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
