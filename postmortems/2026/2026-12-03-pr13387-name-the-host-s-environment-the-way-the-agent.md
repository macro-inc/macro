---
pr: 13387
title: "fix(firecracker-host): name the host's environment the way the agent parses it"
date: 2026-12-03
area: "firecracker-host"
crates: []
paths:
  - "docs/guides/firecracker-host-provisioning.md"
  - "nix/hosts/_nixos/firecracker-host.nix"
severity: user-facing
source: enriched
---

# fix(firecracker-host): name the host's environment the way the agent parses it

[#13387](https://github.com/macro-inc/macro/pull/13387), merged 2026-12-03.

## Symptom

A Firecracker host configured for production could fail to start the agent and be absent from production monitoring.

## Root cause

`firecracker-host.nix` passed `develop` or `production` to `ENVIRONMENT` and the telemetry tag. `macro_env` parses `dev`, `prod`, and `local`, and the monitors use those short tags.

## Fix

The host option uses `dev`, `prod`, and `local`, with `dev` as the default. `docs/guides/firecracker-host-provisioning.md` uses `prod` in the example.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
