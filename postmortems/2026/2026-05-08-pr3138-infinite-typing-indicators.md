---
pr: 3138
title: "fix(channels): infinite typing indicators"
date: 2026-05-08
area: "channels"
crates: []
paths:
  - "js/app/packages/channel/Input/create-typing-tracker.ts"
  - "js/app/packages/channel/Input/tests/create-typing-tracker.test.ts"
  - "js/app/packages/queries/channel/tests/typing.test.ts"
  - "js/app/packages/queries/channel/typing.ts"
severity: user-facing
source: enriched
---

# fix(channels): infinite typing indicators

[#3138](https://github.com/macro-inc/macro/pull/3138), merged 2026-05-08.

## Symptom

Channel typing indicators could stay visible indefinitely if the stop event did not arrive.

## Root cause

In `queries/channel/typing.ts`, a received start event did not give the indicator its own expiry.

## Fix

The receiver tracks an eight-second expiry for each indicator and refreshes it on a new start event. `create-typing-tracker.ts` reissues start while typing continues and still stops after inactivity.

## How it was found

_not recorded_

## Prevention

`channel/Input/tests/create-typing-tracker.test.ts` covers refresh and inactivity. `queries/channel/tests/typing.test.ts` covers expiry and extension after a new start event.

## Prior art

None found.
