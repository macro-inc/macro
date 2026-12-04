---
pr: 1470
title: "fix(channels): lazy action menu blessing"
date: 2026-02-11
area: "channels"
crates: []
paths:
  - "js/app/packages/block-channel/component/Message/MessageContainer.tsx"
  - "js/app/packages/core/component/Message.tsx"
severity: user-facing
source: enriched
---

# fix(channels): lazy action menu blessing

[#1470](https://github.com/macro-inc/macro/pull/1470), merged 2026-02-11.

## Symptom

_not recorded_

## Root cause

`Message.tsx` received hover actions as materialized JSX and rendered the action container without a `hover()` guard.

## Fix

Accept a render callback in `MessageRootProps` and pass the callback from `MessageContainer.tsx`. Invoke it inside the hover-gated action container so the actions are rendered on demand.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
