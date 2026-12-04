---
pr: 3988
title: "fix(channel-bot): stop conflating ambient channel context with the triggering mention"
date: 2026-06-11
area: "channel-bot"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/channel_bots/Cargo.toml"
  - "rust/cloud-storage/channel_bots/src/domain/service.rs"
  - "rust/cloud-storage/channel_bots/src/domain/service/tests.rs"
  - "rust/cloud-storage/channel_bots/src/outbound/agent_loop_responder.rs"
  - "rust/cloud-storage/channels/src/domain/models.rs"
  - "rust/cloud-storage/prompt/src/channel_mention.rs"
  - "rust/cloud-storage/prompt/src/lib.rs"
severity: user-facing
source: enriched
---

# fix(channel-bot): stop conflating ambient channel context with the triggering mention

[#3988](https://github.com/macro-inc/macro/pull/3988), merged 2026-06-11.

## Symptom

A channel bot mentioned in a thread could reply to unrelated discussion in the parent channel instead of the request.

## Root cause

The prompt builder in `channel_bots/src/domain/service.rs` flattened recent channel activity and thread messages into a single transcript.

## Fix

Render thread, channel background, and mention context in distinct blocks and mark the triggering message. Move the system instructions to `prompt/src/channel_mention.rs` and explain how to interpret thread and background context.

## How it was found

_not recorded_

## Prevention

`channel_bots/src/domain/service/tests.rs` covers top-level trigger marking, thread precedence over background, and a trigger omitted from the fetched replies.

## Prior art

None found.
