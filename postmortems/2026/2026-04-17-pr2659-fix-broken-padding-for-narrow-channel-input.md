---
pr: 2659
title: "fix(channnels): fix broken padding for narrow channel input"
date: 2026-04-17
area: "channnels"
crates: []
paths:
  - "js/app/packages/block-channel/component/NewChannelBlockAdapter.tsx"
severity: user-facing
source: enriched
---

# fix(channnels): fix broken padding for narrow channel input

[#2659](https://github.com/macro-inc/macro/pull/2659), merged 2026-04-17.

## Symptom

The message input in a narrow channel lacked horizontal padding.

## Root cause

The flex wrapper in `NewChannelBlockAdapter.tsx` had no horizontal padding utility.

## Fix

Add `px-2` to the wrapper. This adds horizontal inset around the narrow channel content.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
