---
pr: 5096
title: "fix(channels): create team channel with auto join adds team members"
date: 2026-07-22
area: "channels"
crates:
  - "channels"
  - "teams"
paths:
  - ".sqlx/query-554ab371c567d428e70e2e70d02c45fad492cf675abeb6d12a400483f9654a75.json"
  - ".sqlx/query-7c61621a46ce9ff8e10c87417b6cab040a742c03141312fbd8448924136218e4.json"
  - "crates/channels/src/domain/models.rs"
  - "crates/channels/src/domain/ports.rs"
  - "crates/channels/src/domain/service.rs"
  - "crates/channels/src/domain/service/test.rs"
  - "crates/channels/src/outbound/pg_channels_repo.rs"
  - "crates/channels/src/outbound/pg_channels_repo/tests.rs"
  - "crates/teams/src/outbound/team_repo/test.rs"
severity: user-facing
source: enriched
---

# fix(channels): create team channel with auto join adds team members

[#5096](https://github.com/macro-inc/macro/pull/5096), merged 2026-07-22.

## Symptom

The event for a newly created auto-join team channel could omit current team members.

## Root cause

The create flow built the event's participant list separately from the repository operation that added channel participants.

## Fix

Return a `CreatedChannel` containing the channel ID and complete active participant list from the repository. Use those returned participant IDs when emitting the creation event.

## How it was found

_not recorded_

## Prevention

Add `create_auto_join_team_channel_event_includes_current_team_members` in `crates/channels/src/domain/service/test.rs` and update the channel repository tests.

## Prior art

None found.
