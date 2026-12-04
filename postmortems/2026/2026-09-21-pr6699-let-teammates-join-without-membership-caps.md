---
pr: 6699
title: "fix(teams): let teammates join without membership caps"
date: 2026-09-21
area: "teams"
crates:
  - "teams"
paths:
  - "crates/teams/src/domain/model.rs"
  - "crates/teams/src/domain/team_repo.rs"
  - "crates/teams/src/domain/team_service.rs"
  - "crates/teams/src/domain/team_service/test.rs"
  - "crates/teams/src/inbound/axum_router.rs"
  - "crates/teams/src/inbound/axum_router/create_team.rs"
  - "crates/teams/src/inbound/axum_router/test.rs"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(teams): let teammates join without membership caps

[#6699](https://github.com/macro-inc/macro/pull/6699), merged 2026-09-21.

## Symptom

A same-domain signup could create an account without joining its team, and invitations could fail at a membership limit.

## Root cause

Team join, invitation, and acceptance paths enforced the five-member free limit and the caps defined by `TeamPlan::seat_cap`.

## Fix

The teams domain removes the limits and their capacity errors. It keeps paid seat billing where applicable and allows free membership without granting paid roles.

## How it was found

_not recorded_

## Prevention

`crates/teams/src/domain/team_service/test.rs` covers joins and invitations past the former limits.

## Prior art

None found.
