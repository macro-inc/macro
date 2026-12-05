---
pr: 10773
title: "fix(team-agents): roll agent teammates out by their creator, not the agent account"
date: 2026-11-13
area: "team-agents"
crates:
  - "agent_credentials"
  - "agent_git"
  - "agent_harness_service"
  - "authentication_service"
  - "feature_flags"
  - "team_agents"
paths:
  - ".github/workspace-dep-closures.json"
  - ".sqlx/query-7ba38a6e5078f27e3f230797a69ec4456d75fb623cebe2c68c1b0d69687620dd.json"
  - "Cargo.lock"
  - "crates/agent_credentials/AGENTS.md"
  - "crates/agent_credentials/Cargo.toml"
  - "crates/agent_credentials/src/lib.rs"
  - "crates/agent_credentials/src/rollout.rs"
  - "crates/agent_credentials/src/rollout/postgres.rs"
  - "crates/agent_credentials/src/rollout/postgres/test.rs"
  - "crates/agent_credentials/src/rollout/test.rs"
  - "crates/agent_git/AGENTS.md"
  - "crates/agent_git/src/domain/service.rs"
  - "crates/agent_git/src/domain/service/test.rs"
  - "crates/agent_git/tests/smart_http.rs"
  - "crates/feature_flags/AGENTS.md"
  - "crates/team_agents/AGENTS.md"
  - "crates/team_agents/src/domain/service.rs"
  - "crates/team_agents/src/domain/service/test.rs"
  - "docs/design/agent-teammates.md"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/Cargo.toml"
  - "services/agent_harness_service/src/agent_git.rs"
  - "services/agent_harness_service/src/anthropic_gateway.rs"
  - "services/agent_harness_service/src/anthropic_gateway/brain.rs"
  - "services/agent_harness_service/src/anthropic_gateway/test.rs"
  - "services/agent_harness_service/src/main.rs"
  - "services/agent_harness_service/src/public_mcp.rs"
  - "services/agent_harness_service/src/public_mcp/agent_keys.rs"
  - "services/agent_harness_service/src/public_mcp/agent_keys/test.rs"
  - "services/agent_harness_service/src/speech_gateway.rs"
  - "services/agent_harness_service/src/speech_gateway/test.rs"
  - "services/authentication_service/Cargo.toml"
  - "services/authentication_service/src/api/context.rs"
  - "services/authentication_service/src/server.rs"
severity: user-facing
source: enriched
---

# fix(team-agents): roll agent teammates out by their creator, not the agent account

[#10773](https://github.com/macro-inc/macro/pull/10773), merged 2026-11-13.

## Symptom

An invited agent could enroll without its agent environment, fail gateway requests, and leave direct messages unanswered.

## Root cause

Agent-owned calls evaluated the rollout flag against the agent account, which did not match targeting configured for the creator.

## Fix

`crates/agent_credentials/src/rollout` resolves the creator or the team owner fallback and evaluates the flag for that person. Enrollment and the agent-facing gateway paths use the shared decision.

## How it was found

_not recorded_

## Prevention

`crates/agent_credentials/src/rollout/test.rs` and `rollout/postgres/test.rs` cover resolution and flag evaluation, with caller tests in agent enrollment, git, and the harness gateways.

## Prior art

None found.
