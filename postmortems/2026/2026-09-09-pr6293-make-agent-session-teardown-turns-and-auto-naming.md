---
pr: 6293
title: "fix(agent_session): make agent-session teardown, turns, and auto-naming observable"
date: 2026-09-09
area: "agent_session"
crates:
  - "agent_harness"
  - "agent_session"
  - "cursor_cloud_agents"
  - "macro_entrypoint"
paths:
  - "crates/agent_harness/src/outbound/cursor/manager.rs"
  - "crates/agent_session/src/domain/service.rs"
  - "crates/agent_session/src/domain/session/actors.rs"
  - "crates/cursor_cloud_agents/src/domain/service.rs"
  - "crates/macro_entrypoint/src/lib.rs"
  - "crates/macro_entrypoint/src/test.rs"
  - "docs/AGENT_GUIDE/observability.md"
severity: user-facing
source: enriched
---

# fix(agent_session): make agent-session teardown, turns, and auto-naming observable

[#6293](https://github.com/macro-inc/macro/pull/6293), merged 2026-09-09.

## Symptom

When an agent session lost its transport, telemetry could not establish whether the turn had finished or been cut off.

## Root cause

`prompt_content` and `raw_result` lacked spans, and session teardown logged without recording the turn outcome. The default entrypoint filter also had no INFO floor.

## Fix

`cursor_cloud_agents/src/domain/service.rs` restores turn and polling spans. Agent harness and session code record idle checks, stop and disconnect outcomes, and auto-naming. `macro_entrypoint` defaults logging to INFO when no directive is configured.

## How it was found

A report about a missing stop button led to a trace showing a pipe closure after six minutes without enough fields to identify the turn outcome.

## Prevention

`crates/macro_entrypoint/src/test.rs` adds two regression tests for the default logging filter.

## Prior art

- [#6233](https://github.com/macro-inc/macro/pull/6233): Refactored the Cursor turn and polling paths that lost instrumentation.
