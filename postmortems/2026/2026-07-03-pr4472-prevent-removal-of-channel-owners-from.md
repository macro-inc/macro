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
source: enriched
---

# fix(channels): prevent removal of channel owners from participants

[#4472](https://github.com/macro-inc/macro/pull/4472), merged 2026-07-03.

## Symptom

A channel owner could be targeted for removal from the participant list.

## Root cause

`remove_participants` did not check the roles of the requested participants, and the UI's eligibility check omitted the owner role.

## Fix

Reject owner removal in `channels/src/domain/service.rs` before mutating the repository. `ChannelParticipantsTab` and `ParticipantsListItem` also guard the action.

## How it was found

_not recorded_

## Prevention

Added owner rejection and non-owner removal tests in `channels/src/domain/service/test.rs`.

## Prior art

None found.
