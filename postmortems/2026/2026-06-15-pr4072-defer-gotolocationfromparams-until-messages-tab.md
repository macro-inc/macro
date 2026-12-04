---
pr: 4072
title: "fix(channel): defer goToLocationFromParams until messages tab is ready"
date: 2026-06-15
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/NewChannelBlockAdapter.tsx"
  - "js/app/packages/core/orchestrator.tsx"
severity: user-facing
source: enriched
---

# fix(channel): defer goToLocationFromParams until messages tab is ready

[#4072](https://github.com/macro-inc/macro/pull/4072), merged 2026-06-15.

## Symptom

A channel reference, notification, or mention could open the split without jumping to the target message, requiring another click.

## Root cause

`goToLocationFromParams` in `NewChannelBlockAdapter` used an optional channel handle. A call before the Messages tab mounted was dropped.

## Fix

`js/app/packages/block-channel/component/NewChannelBlockAdapter.tsx` stores the handle in a signal. The navigation method uses `awaitCondition` from `core/orchestrator.tsx` to wait for it before calling `goToMessage`.

## How it was found

The PR body records an in-app check that a reference click opened the channel and highlighted the target message in one action.

## Prevention

No new regression test added.

## Prior art

None found.
