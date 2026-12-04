---
pr: 2563
title: "fix(channels): messages sometimes duplicating"
date: 2026-04-14
area: "channels"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/queries/channel/channel-messages.ts"
severity: user-facing
source: enriched
---

# fix(channels): messages sometimes duplicating

[#2563](https://github.com/macro-inc/macro/pull/2563), merged 2026-04-14.

## Symptom

Channel messages could appear twice, and new messages did not reliably scroll the view to the bottom.

## Root cause

`createMessageIndex` maintained a reactive key array separately from mutable items and lookup data.

## Fix

`channel-messages.ts` builds and reconciles the items, keys, and ID map together in one store. `Channel.tsx` reads the resulting store fields for rendering and scroll tracking.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2353](https://github.com/macro-inc/macro/pull/2353): Addressed a rendering failure when a new message arrived in the same channel list.
