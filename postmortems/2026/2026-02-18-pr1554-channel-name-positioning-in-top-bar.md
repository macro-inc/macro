---
pr: 1554
title: "fix(channels): channel name positioning in top bar"
date: 2026-02-18
area: "channels"
crates: []
paths:
  - "js/app/packages/block-channel/component/Top.tsx"
severity: user-facing
source: enriched
---

# fix(channels): channel name positioning in top bar

[#1554](https://github.com/macro-inc/macro/pull/1554), merged 2026-02-18.

## Symptom

The channel name was centered within its top-bar group.

## Root cause

The flex group in `block-channel/component/Top.tsx` used `justify-center`.

## Fix

The group now uses `justify-start`. This aligns the channel name and adjacent controls at the start of the group.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
