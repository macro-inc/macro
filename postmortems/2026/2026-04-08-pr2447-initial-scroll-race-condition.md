---
pr: 2447
title: "fix(channels): initial scroll race condition"
date: 2026-04-08
area: "channels"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/channel/Channel/create-target-message-controller.ts"
  - "js/app/packages/channel/Channel/tests/create-target-message-controller.test.ts"
severity: user-facing
source: enriched
---

# fix(channels): initial scroll race condition

[#2447](https://github.com/macro-inc/macro/pull/2447), merged 2026-04-08.

## Symptom

Opening a channel at a target message could scroll away from the target shortly after opening.

## Root cause

The target-message controller could run `goToMessage` while the thread list's initial scroll retry was still in progress.

## Fix

Pass `didInitialScroll` from `js/app/packages/channel/Channel/Channel.tsx` into `create-target-message-controller.ts`. Wait for the initial scroll to finish before executing the pending target scroll.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2100](https://github.com/macro-inc/macro/pull/2100): previously addressed thread scrolling and channel navigation.
