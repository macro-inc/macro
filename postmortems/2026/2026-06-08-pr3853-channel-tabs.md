---
pr: 3853
title: "fix: channel tabs"
date: 2026-06-08
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/NewChannelBlockAdapter.tsx"
severity: user-facing
source: enriched
---

# fix: channel tabs

[#3853](https://github.com/macro-inc/macro/pull/3853), merged 2026-06-08.

## Symptom

Supported channel tabs other than the call tab were replaced with the default tab.

## Root cause

`NewChannelBlockAdapter.tsx` only returned the requested tab when it was a supported call tab.

## Fix

Preserve the requested tab unless it is the call tab and inline calls are unavailable. Only that unsupported case falls back to `DEFAULT_CHANNEL_TAB`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
