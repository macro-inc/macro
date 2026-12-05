---
pr: 13132
title: "fix(search): name the channel a phone full-text message match opens"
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

# fix(search): name the channel a phone full-text message match opens

[#13132](https://github.com/macro-inc/macro/pull/13132), merged 2026-12-02.

## Symptom

Opening a phone full-text message result could temporarily label its channel “New Channel.”

## Root cause

In `MobileSearchResults.tsx`, the fallback only read names from channel entities. A message hit stored its channel name in `channelName`.

## Fix

Extend `channelFallbackName` to read a message hit's channel name. Pass it through when opening the result while the channel list loads.

## How it was found

_not recorded_

## Prevention

Add a service-shaped message result case in `MobileSearchResults.test.tsx`.

## Prior art

None found.
