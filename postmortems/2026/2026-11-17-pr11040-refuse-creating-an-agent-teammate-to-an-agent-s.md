---
pr: 11040
title: "fix(team-agents): refuse creating an agent teammate to an agent's program"
date: 2026-11-17
area: "team-agents"
crates:
  - "team_agents"
paths:
  - "Cargo.lock"
  - "crates/team_agents/AGENTS.md"
  - "crates/team_agents/Cargo.toml"
  - "crates/team_agents/src/domain/models.rs"
  - "crates/team_agents/src/inbound/axum_router.rs"
  - "crates/team_agents/src/inbound/axum_router/test.rs"
severity: user-facing
source: enriched
---

# fix(team-agents): refuse creating an agent teammate to an agent's program

[#11040](https://github.com/macro-inc/macro/pull/11040), merged 2026-11-17.

## Symptom

An agent program using a team admin's authority could create an agent teammate and incur provisioning costs.

## Root cause

The create route only rejected scoped sessions and did not classify other program credentials.

## Fix

Check `is_program_run` in the `team_agents` router and return HTTP 403 for program calls. Direct user creation still uses the existing settings flow.

## How it was found

The new router regression reached the create handler on the prior implementation.

## Prevention

`crates/team_agents/src/inbound/axum_router/test.rs` adds `a_program_cannot_create_a_team_agent`.

## Prior art

None found.
