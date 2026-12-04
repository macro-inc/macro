---
pr: 4472
title: "fix(channels): prevent removal of channel owners from participants"
date: 2026-07-03
area: "channels"
crates: []
paths:
  - "js/app/packages/channel/Participants/ChannelParticipantsTab.tsx"
  - "js/app/packages/channel/Participants/ParticipantsListItem.tsx"
  - "rust/cloud-storage/channels/src/domain/service.rs"
  - "rust/cloud-storage/channels/src/domain/service/test.rs"
severity: user-facing
source: backfilled
---

# fix(channels): prevent removal of channel owners from participants

[#4472](https://github.com/macro-inc/macro/pull/4472), merged 2026-07-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR adds validation to prevent channel owners from being removed as participants. The change is implemented across both the backend service layer and frontend UI to ensure consistent behavior.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
