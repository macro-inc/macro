---
pr: 11531
title: "fix(agent-git): bound git processes, close the existence oracle, clean up failed creates"
date: 2026-11-20
area: "agent-git"
crates:
  - "agent_git"
  - "agent_harness_service"
  - "team_agents"
paths:
  - "Cargo.lock"
  - "crates/agent_git/AGENTS.md"
  - "crates/agent_git/Cargo.toml"
  - "crates/agent_git/src/domain.rs"
  - "crates/agent_git/src/domain/git_slots.rs"
  - "crates/agent_git/src/domain/models.rs"
  - "crates/agent_git/src/domain/ports.rs"
  - "crates/agent_git/src/domain/service.rs"
  - "crates/agent_git/src/domain/service/test.rs"
  - "crates/agent_git/src/inbound/http.rs"
  - "crates/agent_git/src/outbound/bare_repo_store.rs"
  - "crates/agent_git/src/outbound/git_http_backend.rs"
  - "crates/agent_git/src/outbound/git_http_backend/test.rs"
  - "crates/agent_git/tests/smart_http.rs"
  - "crates/team_agents/src/domain/service.rs"
  - "crates/team_agents/src/domain/service/test.rs"
  - "services/agent_harness_service/src/agent_git.rs"
severity: user-facing
source: enriched
---

# fix(agent-git): bound git processes, close the existence oracle, clean up failed creates

[#11531](https://github.com/macro-inc/macro/pull/11531), merged 2026-11-20.

## Symptom

Repository operations could tie up server processes and delay other changes on the same repository. Error responses could also reveal whether a repository existed.

## Root cause

The Git HTTP backend lacked resource bounds, and repository failures returned different statuses before and after authentication.

## Fix

The agent Git service limits request bodies, process lifetime, and concurrent operations. It normalizes unauthorized repository responses and compensates when repository creation fails after allocating storage.

## How it was found

Security review identified the resource and authorization gaps.

## Prevention

`crates/agent_git/src/outbound/git_http_backend/test.rs` and `crates/agent_git/tests/smart_http.rs` cover limits and HTTP behavior, with domain service tests for repository lifecycle.

## Prior art

None found.
