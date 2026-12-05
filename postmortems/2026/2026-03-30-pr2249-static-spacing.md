---
pr: 2249
title: "fix(new-channels): static spacing"
date: 2026-03-30
area: "new-channels"
crates: []
paths:
  - "js/app/packages/channel/Thread/ThreadTypingIndicator.tsx"
  - "js/app/packages/channel/docs/sticky-scrolling.md"
severity: user-facing
source: enriched
---

# fix(new-channels): static spacing

[#2249](https://github.com/macro-inc/macro/pull/2249), merged 2026-03-30.

## Symptom

The space below a channel thread changed when the typing indicator appeared or disappeared.

## Root cause

`ThreadTypingIndicator` mounted the minimum-height wrapper only when someone was typing.

## Fix

`ThreadTypingIndicator.tsx` keeps the wrapper mounted and toggles only the indicator content. The reserved height stays constant.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
