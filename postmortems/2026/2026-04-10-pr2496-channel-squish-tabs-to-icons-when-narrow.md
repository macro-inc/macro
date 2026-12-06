---
pr: 2496
title: "fix[channel]: squish tabs to icons when narrow"
date: 2026-04-10
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-channel/component/Top.tsx"
  - "js/app/packages/channel/Call/ChannelCallButton.tsx"
severity: user-facing
source: enriched
---

# fix[channel]: squish tabs to icons when narrow

[#2496](https://github.com/macro-inc/macro/pull/2496), merged 2026-04-10.

## Symptom

Text tabs took up space in a narrow channel header.

## Root cause

`ChannelTopLeft` lacked an icon-only variant for collapsed header tabs.

## Fix

`block-channel/component/Top.tsx` supplies icons for the message, attachment, participant, and call tabs. It uses `CollapsibleHeaderItem` to adapt the header to available width.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
