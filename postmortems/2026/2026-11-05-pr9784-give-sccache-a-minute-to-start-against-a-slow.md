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
source: backfilled
---

# fix(ci): give sccache a minute to start against a slow cache backend

[#9784](https://github.com/macro-inc/macro/pull/9784), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Jobs fail with `Timed out waiting for server startup` and pass on a re-run. The sccache server checks its WebDAV backend with a GET, PROPFIND and PUT before it reports ready, and the client waits only 10 seconds. About 6.5% of sccache jobs failed this way on 2026-11-04, when the backend check had slowed. The check is fast again on 2026-11-05, so this guards against the next slowdown.

Measured with the real sccache 0.16.0 on a CI runner, 5 runs per arm ([run](https://github.com/macro-inc/macro/actions/runs/42022397534)):

| Backend | Without the limit | With the limit |
| --- | --- | --- |
| Healthy | starts in 0.1s | starts in 0.1s |
| Real cache behind a 12s delay | 0 of 5 start, fails at 10s | 5 of 5 start, 12.9s |
| Stub, 12s check | 0 of 5 start, fails at 10s | 5 of 5 start, 12.1s |
| Stub, 30s check | 0 of 5 start, fails at 10s | 5 of 5 start, 30.1s |
| Returns 401 or 500, or refuses connections | fails at once | fails at once, same error |
| Hangs | fails at 10s | fails at 60s, same error |

Real failures still fail the job: with the limit set, the start step failed on a 401 backend and on a hanging one, and the next step didn't run. A broken crate still fails to compile through sccache.

## Fix

- The Namespace sccache setup step writes `server_startup_timeout_ms = 60000` to a config file and exports `SCCACHE_CONF`. sccache has no env var for this limit.
- All seven generated workflows that use the step pick it up.
- The one cost: a backend that hangs now fails a job after 60 seconds, not 10.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `.github/workflows/test_macrod_update.yml`

## Prior art

_not recorded_
