---
pr: 4477
title: "fix(channels): keep last participant visible above mobile safe area"
date: 2026-07-06
area: "channels"
crates: []
paths:
  - "js/app/packages/channel/Participants/ParticipantsList.tsx"
severity: user-facing
source: enriched
---

# fix(channels): keep last participant visible above mobile safe area

[#4477](https://github.com/macro-inc/macro/pull/4477), merged 2026-07-06.

## Symptom

The last participant in a channel could sit under the mobile home indicator.

## Root cause

`ParticipantsList.tsx` filled the panel with a virtualized list that lacked a bottom safe-area inset.

## Fix

`ParticipantsList` adds bottom padding based on the safe-area variable so the last row can scroll clear of the indicator.

## How it was found

A user reported that the last participant was obscured and supplied a screenshot.

## Prevention

No new regression test added.

## Prior art

None found.
