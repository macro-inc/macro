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
source: enriched
---

# fix(agent-git): refuse a seed without a creator with 422

[#10733](https://github.com/macro-inc/macro/pull/10733), merged 2026-11-13.

## Symptom

The internal agent repository creation endpoint returned a generic 500 when a persona seed lacked a creator.

## Root cause

The agent Git service mapped `RenderError::MissingCreator` to an internal template failure.

## Fix

`agent_git/src/domain/service.rs` maps the render result to `AgentGitError::MissingCreator`. `inbound/http.rs` reports that caller error as 422.

## How it was found

The failure appeared while debugging teammate invites in development.

## Prevention

`agent_git/src/domain/service/test.rs` covers a seed without a creator.

## Prior art

None found.
