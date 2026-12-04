---
pr: 3897
title: "fix(search): go to target message on result click, reusing mention navigation"
date: 2026-06-09
area: "search"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/core/component/AI/component/tool/Search.tsx"
severity: user-facing
source: backfilled
---

# fix(search): go to target message on result click, reusing mention navigation

[#3897](https://github.com/macro-inc/macro/pull/3897), merged 2026-06-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Clicking a channel-message search-tool result now opens/focuses the split and scrolls to + highlights the target message, reusing the same `goToLocationFromParams` navigation API as channel mentions and notifications. Also fixes the highlight being dropped when navigating to a message that isn't on the channel's initially loaded page — the selection that drives the highlight was auto-cleared before the load-around resolved, so the channel re-asserts it once the target message loads.

Closes MACRO-1759.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
