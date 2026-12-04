---
pr: 6153
title: "fix(local): derive DCS FusionAuth OAuth redirect from instance port"
date: 2026-09-03
area: "local"
crates: []
paths:
  - "tooling/xtask/crates/xtask_local/src/local/fusionauth.rs"
  - "tooling/xtask/crates/xtask_local/src/local/identity.rs"
  - "tooling/xtask/crates/xtask_local/src/local/instance/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/kickstart.rs"
  - "tooling/xtask/crates/xtask_local/src/local/kickstart/test.rs"
severity: internal
source: backfilled
---

# fix(local): derive DCS FusionAuth OAuth redirect from instance port

[#6153](https://github.com/macro-inc/macro/pull/6153), merged 2026-09-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Named instances publish document_cognition_service at port-base + offset (31014 for --port-base 31000), but the FusionAuth kickstart still authorized http://localhost:8085/oauth/redirect. MCP connector OAuth then completes at the provider and fails on callback.

Pass the instance DocCognition port into kickstart so the registered redirect tracks the host port that is actually bound.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
