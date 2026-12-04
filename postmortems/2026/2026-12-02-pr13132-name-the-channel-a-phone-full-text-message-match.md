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
source: backfilled
---

# fix(search): name the channel a phone full-text message match opens

[#13132](https://github.com/macro-inc/macro/pull/13132), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Phone Search's full-text results list a message hit as a `channel_message` entity, which carries its channel's name in `channelName`, so the fallback name added for channel opens never reached it and the channel still opened as "New Channel" while the cache was slow. The fallback now reads that name for message hits too, and the unit test feeds a message hit as the service returns it. Desktop opens need no change: with the cache held, Cmd+K's name rows and the Search view's message matches already open the channel with its name, from the Chat view's own channel list.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/mobile/MobileSearchResults.test.tsx`

## Prior art

_not recorded_
