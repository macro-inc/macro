---
pr: 3310
title: "fix(channel): stop findbar previous from wrapping past most recent"
date: 2026-05-15
area: "channel"
crates: []
paths:
  - "js/app/packages/block-pdf/component/SimpleSearch.tsx"
  - "js/app/packages/channel/Channel/create-channel-find-bar.ts"
  - "js/app/packages/core/component/FindBar.tsx"
  - "js/app/packages/core/component/createFindBarController.ts"
severity: user-facing
source: backfilled
---

# fix(channel): stop findbar previous from wrapping past most recent

[#3310](https://github.com/macro-inc/macro/pull/3310), merged 2026-05-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Channel findbar previous-match action no longer wraps from the most recent result to the oldest. Next still wraps from the last result back to the first. Adds `wrapPrevious`/`wrapNext` options to `createFindBarController` (both default to true) and opts the channel into `wrapPrevious: false`.

this is a temporary workaround until we have global wrap around

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
