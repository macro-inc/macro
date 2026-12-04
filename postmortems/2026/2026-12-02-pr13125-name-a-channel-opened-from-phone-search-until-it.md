---
pr: 13125
title: "fix(search): name a channel opened from phone Search until it loads"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): name a channel opened from phone Search until it loads

[#13125](https://github.com/macro-inc/macro/pull/13125), merged 2026-12-02.

## Symptom

A channel opened from phone search could temporarily show New Channel instead of its name.

## Root cause

The header waited for the channel list cache, and the mobile search navigation supplied no `channelFallbackName`.

## Fix

`MobileSearchResults.tsx` passes the channel name from either the name result or full-text match. The channel can use it until the list resolves.

## How it was found

_not recorded_

## Prevention

`MobileSearchResults.test.tsx` checks fallback names for both result types.

## Prior art

None found.
