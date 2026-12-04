---
pr: 9784
title: "fix(ci): give sccache a minute to start against a slow cache backend"
date: 2026-11-05
area: "ci"
crates: []
paths:
  - ".github/workflows/build_agent_daemon_on_tag.yml"
  - ".github/workflows/build_web_app.yml"
  - ".github/workflows/cargo_workspace_dependency_check.yml"
  - ".github/workflows/code_check_cloud_storage.yml"
  - ".github/workflows/deploy_preview.yml"
  - ".github/workflows/test_macrod_update.yml"
  - ".github/workflows/web-app-check-main.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/steps.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/steps/test.rs"
severity: ci
source: enriched
---

# fix(ci): give sccache a minute to start against a slow cache backend

[#9784](https://github.com/macro-inc/macro/pull/9784), merged 2026-11-05.

## Symptom

CI jobs intermittently failed with `Timed out waiting for server startup` and succeeded when rerun.

## Root cause

The sccache server checked WebDAV before reporting readiness, while its client allowed only ten seconds.

## Fix

Generated workflows write an sccache config with `server_startup_timeout_ms = 60000` and pass it through `SCCACHE_CONF`. Slow readiness checks can finish within the longer limit.

## How it was found

CI failures increased during a backend slowdown. Timed tests reproduced the ten-second failure with a delayed cache backend.

## Prevention

`tooling/xtask/crates/xtask_workflows/src/workflows/steps/test.rs` updates generated step coverage for the sccache startup timeout.

## Prior art

None found.
