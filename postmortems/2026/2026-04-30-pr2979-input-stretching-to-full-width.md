---
pr: 2979
title: "fix(channels): input stretching to full width"
date: 2026-04-30
area: "channels"
crates: []
paths:
  - "js/app/packages/channel/Input/ChannelInput.tsx"
severity: user-facing
source: enriched
---

# fix(channels): input stretching to full width

[#2979](https://github.com/macro-inc/macro/pull/2979), merged 2026-04-30.

## Symptom

The channel input stretched to full width.

## Root cause

`ChannelInput.tsx` rendered `Input.Root` inside the depth-two `Panel`.

## Fix

`ChannelInput` places `Panel` inside `Input.Root`. The input root becomes the outer layout element.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
