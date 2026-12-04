---
pr: 10733
title: "fix(agent-git): refuse a seed without a creator with 422"
date: 2026-11-13
area: "agent-git"
crates:
  - "agent_git"
paths:
  - "crates/agent_git/src/domain/models.rs"
  - "crates/agent_git/src/domain/service.rs"
  - "crates/agent_git/src/domain/service/test.rs"
  - "crates/agent_git/src/inbound/http.rs"
severity: user-facing
source: backfilled
---

# fix(agent-git): refuse a seed without a creator with 422

[#10733](https://github.com/macro-inc/macro/pull/10733), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

`POST /agent-git/internal/repos` with a persona seed that has no creator returned 500 "internal error" and logged `agent git request failed`, so a caller's mistake looked like a server failure. Found while debugging agent teammate invites on dev.

## Fix

A new `AgentGitError::MissingCreator`, returned for `RenderError::MissingCreator` and mapped to 422. Other template render failures stay internal. Covered by a service test.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
