---
pr: 2699
title: "fix[mobile]: channel padding"
date: 2026-04-20
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-channel/component/NewChannelBlockAdapter.tsx"
severity: user-facing
source: enriched
---

# fix[mobile]: channel padding

[#2699](https://github.com/macro-inc/macro/pull/2699), merged 2026-04-20.

## Symptom

The mobile channel wrapper showed side padding.

## Root cause

`NewChannelBlockAdapter` used `px-2` at all widths.

## Fix

`js/app/packages/block-channel/component/NewChannelBlockAdapter.tsx` adds `mobile:px-0`
to the wrapper. Mobile channels no longer inherit the side gutters.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2659](https://github.com/macro-inc/macro/pull/2659): Also fixes horizontal spacing in narrow channel layouts.
