---
pr: 4881
title: "fix(xtask): bound health-probe curls and detect wedged Docker port forwarding in doctor-local"
date: 2026-07-16
area: "xtask"
crates: []
paths:
  - "tooling/xtask/crates/xtask_local/src/local/doctor.rs"
  - "tooling/xtask/crates/xtask_local/src/local/frontend.rs"
  - "tooling/xtask/crates/xtask_local/src/local/fusionauth.rs"
  - "tooling/xtask/crates/xtask_local/src/local/mod.rs"
severity: internal
source: backfilled
---

# fix(xtask): bound health-probe curls and detect wedged Docker port forwarding in doctor-local

[#4881](https://github.com/macro-inc/macro/pull/4881), merged 2026-07-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Docker Desktop's VM can wedge so container port bindings are configured but never activated on the host; health probes then hang per attempt (a nominal 2-minute LocalStack wait ran 17 minutes) because the forwarder accepts the connection and stalls. Adds `--max-time 3` to the orchestrator's probe curls so waits keep their intended budgets, and a `doctor-local` check that compares configured (`HostConfig.PortBindings`) vs active (`NetworkSettings.Ports`) bindings on the instance's running containers and points at a Docker Desktop restart when they diverge.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
