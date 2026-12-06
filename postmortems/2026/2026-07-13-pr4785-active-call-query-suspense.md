---
pr: 4785
title: "fix(channels): active call query suspense"
date: 2026-07-13
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/lib/queries/call/call.ts"
severity: user-facing
source: enriched
---

# fix(channels): active call query suspense

[#4785](https://github.com/macro-inc/macro/pull/4785), merged 2026-07-13.

## Symptom

Loading the active-call query could suspend the channel view.

## Root cause

`ActiveCallMessage` had no local Suspense boundary, and `useActiveCallQuery` had no placeholder.

## Fix

Wrap `ActiveCallMessage` in `DebugSuspense` in `Channel.tsx`. Supply a null placeholder in `lib/queries/call/call.ts` while the query loads.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
