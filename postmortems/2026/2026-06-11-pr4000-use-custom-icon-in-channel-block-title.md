---
pr: 4000
title: "fix(icon): use custom icon in channel block title"
date: 2026-06-11
area: "icon"
crates: []
paths:
  - "js/app/packages/block-channel/component/Top.tsx"
severity: user-facing
source: enriched
---

# fix(icon): use custom icon in channel block title

[#4000](https://github.com/macro-inc/macro/pull/4000), merged 2026-06-11.

## Symptom

The default channel icon in the block title was a generic hash.

## Root cause

`TopIcon` in `Top.tsx` used `HashIcon` as its fallback.

## Fix

`TopIcon` uses the shared wide-channel asset as the fallback. Channels without a custom icon render the channel glyph.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
