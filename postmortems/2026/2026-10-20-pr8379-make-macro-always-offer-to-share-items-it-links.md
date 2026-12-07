---
pr: 8379
title: "fix(channels): make a teammate always offer to share items it links"
date: 2026-10-20
area: "channels"
crates:
  - "channel_bots"
  - "prompt"
paths:
  - "crates/channel_bots/src/outbound/agent_loop_responder.rs"
  - "crates/prompt/src/channel_mention.rs"
severity: user-facing
source: enriched
---

# fix(channels): make a teammate always offer to share items it links

[#8379](https://github.com/macro-inc/macro/pull/8379), merged 2026-10-20.

## Symptom

The channel assistant could link a newly created item without offering to share it, leaving channel members unable to open it.

## Root cause

The channel prompt asked the model to guess whether the audience could already open the item and was placed ahead of the tool prompt.

## Fix

Make the share offer explicit for newly created or linked items in `crates/prompt/src/channel_mention.rs`. Put the channel rules after the tool prompt in `agent_loop_responder.rs`.

## How it was found

_not recorded_

## Prevention

Update the prompt assertion for the newly created item wording in `channel_mention.rs`.

## Prior art

- [#7851](https://github.com/macro-inc/macro/pull/7851): Introduced the earlier channel sharing instruction.
