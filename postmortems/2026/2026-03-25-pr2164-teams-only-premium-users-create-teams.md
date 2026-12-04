---
pr: 2164
title: "fix(teams) only premium users create teams"
date: 2026-03-25
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/roles_and_permissions/src/domain/port.rs"
  - "rust/cloud-storage/roles_and_permissions/src/domain/service.rs"
  - "rust/cloud-storage/teams/src/domain/team_repo.rs"
  - "rust/cloud-storage/teams/src/domain/team_service.rs"
  - "rust/cloud-storage/teams/src/inbound/axum_router/create_team.rs"
  - "rust/cloud-storage/teams/src/inbound/axum_router/middleware.rs"
severity: user-facing
source: enriched
---

# fix(teams) only premium users create teams

[#2164](https://github.com/macro-inc/macro/pull/2164), merged 2026-03-25.

## Symptom

Users without the professional-features permission could create teams.

## Root cause

The team creation endpoint had no `ReadProfessionalFeatures` permission check.

## Fix

Expose user permissions through the roles and permissions repository and service. Check `CREATE_TEAM_PERMISSION` in the teams creation flow, which now rejects requests lacking `ReadProfessionalFeatures`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
