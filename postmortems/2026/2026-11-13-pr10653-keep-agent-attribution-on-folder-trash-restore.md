---
pr: 10653
title: "fix(drive): keep agent attribution on folder trash, restore and purge"
date: 2026-11-13
area: "drive"
crates:
  - "projects"
paths:
  - "Cargo.lock"
  - "crates/projects/Cargo.toml"
  - "crates/projects/src/inbound/axum_router/delete_project.rs"
  - "crates/projects/src/inbound/axum_router/tests.rs"
severity: user-facing
source: enriched
---

# fix(drive): keep agent attribution on folder trash, restore and purge

[#10653](https://github.com/macro-inc/macro/pull/10653), merged 2026-11-13.

## Symptom

Folder trash, restore and purge events could lose agent attribution, preventing routines from recognizing their own writes.

## Root cause

The REST handlers spawned work without carrying the attribution task-local, which project events use for agent and routine metadata.

## Fix

Wrap the spawned future in `agent_correlation::context::capture` in `delete_project.rs`. Keep the existing detached task and tracing context.

## How it was found

_not recorded_

## Prevention

Add `run_on_own_task_keeps_the_agent_attribution` in `crates/projects/src/inbound/axum_router/tests.rs`.

## Prior art

- [#10646](https://github.com/macro-inc/macro/pull/10646): Moved folder operations onto their own task.
