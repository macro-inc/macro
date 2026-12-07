---
pr: 10393
title: "fix(teams): return 409 when creating a team while already on one"
date: 2026-11-12
area: "teams"
crates:
  - "sdk"
  - "teams"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-auth/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "crates/teams/AGENTS.md"
  - "crates/teams/src/domain/model.rs"
  - "crates/teams/src/inbound/axum_router.rs"
  - "crates/teams/src/inbound/axum_router/create_team.rs"
  - "crates/teams/src/outbound/team_repo.rs"
  - "crates/teams/src/outbound/team_repo/test.rs"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
severity: user-facing
source: enriched
---

# fix(teams): return 409 when creating a team while already on one

[#10393](https://github.com/macro-inc/macro/pull/10393), merged 2026-11-12.

## Symptom

Creating a team while already on a team returned HTTP 500 and a generic error.

## Root cause

The repository hit one of the unique-owner or unique-membership constraints and mapped the SQL failure to a generic creation error.

## Fix

The team repository maps either constraint to `CreateTeamError::AlreadyOnTeam`. The create route returns 409, and the web and SDK contracts include that response.

## How it was found

Development QA reproduced the error with an account that already belonged to a team.

## Prevention

`teams/src/outbound/team_repo/test.rs` covers the unique-constraint mapping.

## Prior art

None found.
