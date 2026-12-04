---
pr: 1044
title: "fix(soup): nav to search result message on enter"
date: 2026-01-15
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/SoupContext.tsx"
severity: user-facing
source: enriched
---

# fix(soup): nav to search result message on enter

[#1044](https://github.com/macro-inc/macro/pull/1044), merged 2026-01-15.

## Symptom

Pressing Enter on a search result opened its entity without jumping to the single matching message or content location.

## Root cause

`createNavigationEntityListShortcut` in `js/app/packages/app/component/SoupContext.tsx` opened the entity without passing search-hit location data.

## Fix

The key handler reads `contentHitData` when the entity is a search result. It passes the hit location to navigation when there is exactly one hit.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
