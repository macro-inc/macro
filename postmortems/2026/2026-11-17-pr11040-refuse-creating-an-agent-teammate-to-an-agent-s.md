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
source: backfilled
---

# fix(team-agents): refuse creating an agent teammate to an agent's program

[#11040](https://github.com/macro-inc/macro/pull/11040), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Creating an agent teammate adds a member to the team, mints that member's API key and buys a computer. `POST /team_agents` only refused scoped sessions. An ordinary code-mode program acting as a team admin could therefore add a member with its own key and spend money.

## Fix

- `POST /team_agents` refuses, with 403, a credential signed for an agent or a routine run, or a request with the code-mode header (`macro_authorization::is_program_run`). The message points the user to Settings, Agents.
- A person's session is unaffected. The SDK does not expose the route: it is in `skipped.ts`, as an admin app flow.
- The crate gets its first router test. The test depends on the crate with `inbound` enabled, which is listed in `cargo-shear`'s ignore list.

Red/green: `a_program_cannot_create_a_team_agent` failed on main, where the program reached the service and got 404. It passes now, and a person still reaches the service.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
