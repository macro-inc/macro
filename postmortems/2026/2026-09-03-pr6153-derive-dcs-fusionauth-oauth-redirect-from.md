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
source: enriched
---

# fix(local): derive DCS FusionAuth OAuth redirect from instance port

[#6153](https://github.com/macro-inc/macro/pull/6153), merged 2026-09-03.

## Symptom

MCP OAuth could finish at the provider and then fail its callback on a named local instance.

## Root cause

`kickstart.rs` registered a fixed cognition callback port, even though named instances publish that service at a port derived from their port base.

## Fix

`fusionauth.rs` passes the instance's cognition port to kickstart. The redirect list uses the shared `identity::oauth_redirect_uri` helper with that port.

## How it was found

_not recorded_

## Prevention

`tooling/xtask/crates/xtask_local/src/local/instance/test.rs` and `tooling/xtask/crates/xtask_local/src/local/kickstart/test.rs` verify the default and named-instance port and callback.

## Prior art

None found.
