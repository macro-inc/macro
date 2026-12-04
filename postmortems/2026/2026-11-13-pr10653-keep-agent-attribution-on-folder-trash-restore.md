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
source: backfilled
---

# fix(drive): keep agent attribution on folder trash, restore and purge

[#10653](https://github.com/macro-inc/macro/pull/10653), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

#10646 moved folder trash, restore and purge in the REST handlers onto their own task, but spawned it without `agent_correlation::context::capture`. That context is a task-local, and project events read it to stamp `agent_correlation_id`, `routine_id` and `agent_verb`, so folder operations made through the API by agents or routines lost that attribution, which routines rely on to ignore their own writes. This wraps the spawn in `capture`, as the GraphQL entity mutations already do, with a test that fails without it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/projects/src/inbound/axum_router/tests.rs`

## Prior art

_not recorded_
