---
pr: 6018
title: "fix(calls): stop stale call state from auto-initiating a call on wake"
date: 2026-08-31
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/channel/Call/CallStartedNotifier.tsx"
  - "apps/web/src/features/channel/Call/auto-rejoin.ts"
  - "apps/web/src/features/channel/Call/tests/auto-rejoin.test.ts"
  - "apps/web/src/features/channel/Call/use-call.ts"
severity: user-facing
source: enriched
---

# fix(calls): stop stale call state from auto-initiating a call on wake

[#6018](https://github.com/macro-inc/macro/pull/6018), merged 2026-08-31.

## Symptom

Waking a laptop could unexpectedly start a new channel call.

## Root cause

Automatic rejoin could fire after suspension and call a get-or-create endpoint even after the original call ended. An unsuccessful deep-link join could also leave its auto-join flag behind.

## Fix

Gate rejoin in `use-call.ts` on wall-clock timing and the original call still being active. Clear the deep-link join flag once the attempt settles in `NewChannelBlockAdapter.tsx`, and guard the notification join path against stale state.

## How it was found

A user reported a call starting on wake without interaction.

## Prevention

The PR body records unit coverage for the rejoin guards extracted to `auto-rejoin.ts`.

## Prior art

None found.
