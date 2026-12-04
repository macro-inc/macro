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
source: backfilled
---

# fix(team-agents): roll agent teammates out by their creator, not the agent account

[#10773](https://github.com/macro-inc/macro/pull/10773), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

`enable-agent-teammates` was evaluated for the agent's own account on everything the agent itself calls. PostHog targeting (for example by email domain) never matches an agent's `@agents.macro.invalid` address, so an invited agent's computer enrolled as a plain one (no agent environment, the agent never starts), and its git, Anthropic gateway, speech gateway and MCP keys were refused the same way. DMs to the agent got no answer.

## Fix

- `agent_credentials::rollout`: one rule for an agent's own calls. `agent_teammates_enabled` reads the agent's creator (`team_agents.created_by`, or the team's owner once the creator's account is deleted) through an `AgentCreators` port and evaluates the flag for that person. Its warnings carry the agent's telemetry id. `PgAgentCreators` (new `postgres` feature) is the adapter; `FakeAgentCreators` is for tests.
- Gates moved to it: `team_agents` `issue_enrollment` (new `Creators` port, wired in authentication_service), `agent_git` clone/push, and in `agent_harness_service` `BrainRollout`, which backs `/brain/anthropic`, `/brain/inference/{stt,tts}` and the public MCP's agent API keys (which drop their separate `team_agents` lookup: the rollout check already refuses an account without a row). Checks for an acting person (invite, list, remove, voice, the voice catalog) are unchanged.
- Fails closed: no flag provider, no `team_agents` row, or a failed lookup or flag load. A deleted creator (`created_by` is `ON DELETE SET NULL`) falls back to the team owner. A creator who has left the team still decides: the flag is a rollout gate, not authorization, and a team stops an agent by removing it.
- The enrollment log line now says it checked the creator's rollout.
- Docs: `docs/design/agent-teammates.md` Flags section, and the `agent_credentials`, `agent_git`, `team_agents`, `feature_flags` and `agent_harness_service` AGENTS.md.

Query review: the one new query (`COALESCE(created_by, owner_id)` from `team_agents` joined to `team`) is two primary-key index scans returning at most one row. The brain route runs it once per model request, next to the PostHog load it already did; caching it is a follow-up.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/agent_git/tests/smart_http.rs`

## Prior art

_not recorded_
