---
pr: 5298
title: "fix(bots): allow channel member to create a scoped bot to a channel"
date: 2026-07-30
area: "bots"
crates:
  - "bots"
paths:
  - "crates/bots/src/inbound/axum_router.rs"
  - "crates/bots/src/inbound/axum_router/tests.rs"
  - "crates/bots/src/inbound/channel_webhook_router.rs"
  - "crates/bots/src/inbound/channel_webhook_router/tests.rs"
severity: user-facing
source: enriched
---

# fix(bots): allow channel member to create a scoped bot to a channel

[#5298](https://github.com/macro-inc/macro/pull/5298), merged 2026-07-30.

## Symptom

Ordinary channel members could not create a bot scoped to that channel.

## Root cause

The channel bot and webhook router paths required an `AdminParticipantRole` access receipt.

## Fix

Change the channel-scoped access extractors to `MemberParticipantRole` in `axum_router.rs` and `channel_webhook_router.rs`, allowing channel members to manage those bots.

## How it was found

_not recorded_

## Prevention

Remove the outdated member-rejection cases from both channel router test modules.

## Prior art

None found.
