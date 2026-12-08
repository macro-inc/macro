---
pr: 12376
title: "fix(agents): accept Windows workspace paths when macrod opens a session"
date: 2026-11-29
area: "agents"
crates:
  - "agent_session"
paths:
  - "Cargo.lock"
  - "crates/agent_session/Cargo.toml"
  - "crates/agent_session/src/inbound/axum_router.rs"
  - "crates/agent_session/src/inbound/axum_router/test.rs"
  - "crates/agent_session/src/inbound/axum_router/test/workspace.rs"
severity: user-facing
source: enriched
---

# fix(agents): accept Windows workspace paths when macrod opens a session

[#12376](https://github.com/macro-inc/macro/pull/12376), merged 2026-11-29.

## Symptom

Starting a native agent on Windows could time out because session creation rejected the runtime's workspace with 422.

## Root cause

`validate_workspace` only recognized absolute paths starting with `/`, although the workspace belongs to the runtime's machine.

## Fix

Parse supported Windows absolute paths alongside Unix paths in the agent session router's `workspace.rs`. Continue rejecting relative paths.

## How it was found

The PR body records the native process logging `workspace must be an absolute path` before the composer timed out.

## Prevention

`crates/agent_session/src/inbound/axum_router/test/workspace.rs` covers accepted and rejected path forms.

## Prior art

None found.
