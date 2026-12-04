---
pr: 6197
title: "fix(channels): attribute AI-created channels to Automation"
date: 2026-09-04
area: "channels"
crates:
  - "channels"
paths:
  - "crates/channels/src/domain/ports.rs"
  - "crates/channels/src/domain/service.rs"
  - "crates/channels/src/domain/service/test.rs"
  - "crates/channels/src/inbound/toolset/create_channel.rs"
  - "crates/channels/src/inbound/toolset/test.rs"
severity: user-facing
source: enriched
---

# fix(channels): attribute AI-created channels to Automation

[#6197](https://github.com/macro-inc/macro/pull/6197), merged 2026-09-04.

## Symptom

Activity attributed an AI-created channel to the user while attributing the AI's follow-up message to Automation.

## Root cause

`create_channel.rs` supplied a user sender to a service path that attributed creation to the owner. The channel service had no create method taking both the owner and a bot actor.

## Fix

`ChannelService::create_channel_on_behalf` records the bot as the activity actor acting for the owner. The CreateChannel tool passes its context actor, and the system helper uses the same service path.

## How it was found

A local Activity reproduction showed different attribution for the create and send steps of the same turn.

## Prevention

`crates/channels/src/domain/service/test.rs` covers creation attribution. `crates/channels/src/inbound/toolset/test.rs` checks use of the tool context actor.

## Prior art

- [#6050](https://github.com/macro-inc/macro/pull/6050): Earlier activity attribution change that this fix extends to channel creation.
- [#5919](https://github.com/macro-inc/macro/pull/5919): Added the channel creation tool using the user-attributed path.
