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
source: backfilled
---

# fix(channels): attribute AI-created channels to Automation

[#6197](https://github.com/macro-inc/macro/pull/6197), merged 2026-09-04.

## Symptom

_not recorded_

## Root cause

Activity showed "You created" for a channel the AI created with CreateChannel, then "Automation sent a message" in the same turn. CreateChannel always called `create_channel` with a user `Sender`. The domain rebuilds that sender as the owner, so Created is the user. SendChannelMessage already posts as the tool bot with `triggered_by` set to the user.

This is the #6050 follow-up for CreateChannel. The domain did not accept a bot principal on create. PR #5919 added the tool without widening that port. The desired end state is the AI acting for the requesting user, not a product exception.

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- `cargo test -p channels --features ai_tools --lib inbound::toolset`: 28 passed, including `create_private_channel_does_not_resolve_a_team` and `create_private_channel_uses_the_context_actor_for_the_user`.
- `create_channel_on_behalf_attributes_created_to_the_bot`: passed.
- `create_system_channel_event_uses_system_actor`: passed.
- `signup_support_channel_via_user_create_channel_attributes_created_to_owner`: passed.
- Local Activity before remount. AI CreateChannel rendered "You created # Attribution Repro Channel" while the message rendered "Automation sent a message".
- Local Activity after remount. AI CreateChannel renders "Automation created # Postfix Attr Channel". The follow-up message renders "Automation sent a message in # Postfix Attr Channel". HTTP Create still renders "You created # HTTP Attr Channel".
- CI `cloud storage code check` is green after rustfmt.

[Before. Activity shows You created for the AI channel](https://cursor.com/agents/bc-fc8043d0-d298-4762-a654-2d180cdafa3b/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Factivity-prefix-you-created.webp)
[After. Automation created the AI channel. You created the HTTP channel](https://cursor.com/agents/bc-fc8043d0-d298-4762-a654-2d180cdafa3b/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Factivity-postfix-attribution.webp)
[postfix-activity-attribution.mp4](https://cursor.com/agents/bc-fc8043d0-d298-4762-a654-2d180cdafa3b/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fpostfix-activity-attribution.mp4)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-fc8043d0-d298-4762-a654-2d180cdafa3b?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-fc8043d0-d298-4762-a654-2d180cdafa3b&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
