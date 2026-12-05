---
pr: 11039
title: "fix(teams): refuse invites and membership changes to an agent's program"
date: 2026-11-17
area: "teams"
crates:
  - "sdk"
  - "teams"
paths:
  - "crates/teams/AGENTS.md"
  - "crates/teams/src/inbound/axum_router.rs"
  - "crates/teams/src/inbound/axum_router/test.rs"
  - "packages/sdk/README.md"
  - "packages/sdk/src/entities/teams/team.ts"
severity: user-facing
source: enriched
---

# fix(teams): refuse invites and membership changes to an agent's program

[#11039](https://github.com/macro-inc/macro/pull/11039), merged 2026-11-17.

## Symptom

Team membership and sharing controls accepted delegation contexts intended for agent work.

## Root cause

The team router applied member authorization without a separate restriction on delegated programs or bots for these mutations.

## Fix

Add `refuse_programs` to the affected team router operations. Reject delegated program and bot identities and fail closed if credential verification fails.

## How it was found

_not recorded_

## Prevention

Add route authorization coverage in `crates/teams/src/inbound/axum_router/test.rs`.

## Prior art

None found.
