---
pr: 12520
title: "fix(teams): keep user ids out of team membership spans"
date: 2026-11-30
area: "teams"
crates:
  - "teams"
paths:
  - "crates/teams/src/domain/events.rs"
  - "crates/teams/src/domain/team_service.rs"
  - "crates/teams/src/outbound/crm_enqueuer.rs"
  - "crates/teams/src/outbound/team_repo.rs"
severity: user-facing
source: backfilled
---

# fix(teams): keep user ids out of team membership spans

[#12520](https://github.com/macro-inc/macro/pull/12520), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

The team membership spans an agent teammate invite passes through (`join_team_directly`, `add_user_to_team`, `add_team_agent`, `undo_team_agent_join`, `is_seat_included`, `remove_user_from_team`, `enqueue_populate_crm_for_user`) recorded user ids through `#[tracing::instrument]`'s `Debug` capture. User ids are emails. `join_method` also carried the inviting admin's id. The same spans run for every human join.

## Fix

Those spans skip the user id arguments, following the observability rule (skip user ids or use explicit fields). `join_team_directly` records `join_method` as its variant name only (`TeamJoinMethod` derives `strum::IntoStaticStr`). The invite's own spans above them already carry the agent's hashed id, so traces stay searchable by it. Telemetry only.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
