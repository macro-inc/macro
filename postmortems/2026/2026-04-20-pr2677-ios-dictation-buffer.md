---
pr: 2677
title: "fix: ios dictation buffer"
date: 2026-04-20
area: "repo"
crates: []
paths:
  - "js/app/packages/channel/Input/ChannelInput.tsx"
severity: user-facing
source: enriched
---

# fix: ios dictation buffer

[#2677](https://github.com/macro-inc/macro/pull/2677), merged 2026-04-20.

## Symptom

On some iOS versions, sending a dictated channel message repopulated the composer with the sent text.

## Root cause

`clearComposer` cleared the editor while it still held focus, allowing dictation to write its buffered text back.

## Fix

`js/app/packages/channel/Input/ChannelInput.tsx` blurs the editor on iOS before clearing it so dictation can finalize. It focuses the editor on the next animation frame after the editor update.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
