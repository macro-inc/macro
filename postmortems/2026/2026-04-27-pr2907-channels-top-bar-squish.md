---
pr: 2907
title: "fix[channels]: top bar squish"
date: 2026-04-27
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/components/SplitLabel.tsx"
  - "js/app/packages/block-channel/component/Top.tsx"
severity: user-facing
source: enriched
---

# fix[channels]: top bar squish

[#2907](https://github.com/macro-inc/macro/pull/2907), merged 2026-04-27.

## Symptom

Long channel names could squeeze the other controls in the channel top bar.

## Root cause

`ChannelTopLeft` passed the full channel label to `SplitLabel`, which had no display-length limit.

## Fix

`SplitLabel.tsx` adds an optional maximum display length and an ellipsis. `Top.tsx` uses truncation for the channel name and adjusts the header layout so the icon and tabs can fit.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
