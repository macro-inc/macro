---
pr: 5759
title: "Fix mobile layout for channel participants list scrolling"
date: 2026-08-19
area: "unknown"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Participants/ChannelParticipantsTab.tsx"
  - "apps/web/src/features/channel/Participants/ParticipantsList.tsx"
severity: user-facing
source: backfilled
---

# Fix mobile layout for channel participants list scrolling

[#5759](https://github.com/macro-inc/macro/pull/5759), merged 2026-08-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Adjusts the channel participants tab layout to account for mobile bottom chrome (dock and accessory regions) that floats over the content, ensuring the participants list can scroll clear of these UI elements.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
