---
pr: 6882
title: "fix(macrod): run the installed CLI behind the npm ACP adapters, and own the child spawn"
date: 2026-09-23
area: "macrod"
crates:
  - "channels"
  - "coding_agent_worker"
paths:
  - "Cargo.lock"
  - "Cargo.toml"
  - "crates/channels/src/domain/dm.rs"
  - "crates/coding_agent_worker/Cargo.toml"
  - "crates/coding_agent_worker/config.example.toml"
  - "crates/coding_agent_worker/src/config.rs"
  - "crates/coding_agent_worker/src/config/test.rs"
  - "crates/coding_agent_worker/src/daemon.rs"
  - "crates/coding_agent_worker/src/daemon/test.rs"
  - "crates/coding_agent_worker/src/harness.rs"
  - "crates/coding_agent_worker/src/harness/test.rs"
  - "crates/coding_agent_worker/src/main.rs"
  - "crates/coding_agent_worker/src/outbound/acp_probe.rs"
  - "crates/coding_agent_worker/src/outbound/acp_probe/test.rs"
  - "crates/coding_agent_worker/src/outbound/acp_process.rs"
  - "crates/coding_agent_worker/src/outbound/acp_process/test.rs"
  - "crates/coding_agent_worker/src/outbound/mod.rs"
  - "crates/coding_agent_worker/src/runtime/test.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog/claude_code.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog/codex.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog/npm_adapter.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog/test.rs"
  - "crates/coding_agent_worker/src/tui/app.rs"
  - "crates/coding_agent_worker/src/tui/config_form.rs"
  - "crates/coding_agent_worker/src/tui/config_form/test.rs"
  - "crates/coding_agent_worker/src/tui/quickstart.rs"
  - "crates/coding_agent_worker/src/tui/quickstart/test.rs"
  - "crates/coding_agent_worker/src/tui/runner.rs"
  - "crates/coding_agent_worker/src/tui/ui.rs"
severity: user-facing
source: backfilled
---

# fix(macrod): run the installed CLI behind the npm ACP adapters, and own the child spawn

[#6882](https://github.com/macro-inc/macro/pull/6882), merged 2026-09-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

86 tests, including the seam these two changes created: the configured
environment reaches the spawned child, and it *adds to* rather than replaces the
inherited one — the adapters still need `PATH` and `HOME`.

Supervision tests are ported from the SDK's own: exit status preserved, stderr
tail and truncation notice, a grandchild killed through a wrapper, a
half-closed stdout not hanging, plus cwd applied and untouched on spawn failure.

`process_is_running` reads `/proc/<pid>/stat` rather than shelling out to `ps`,
which answered differently in CI's container and reported live processes as dead.

## Prior art

_not recorded_
