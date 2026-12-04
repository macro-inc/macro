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
source: backfilled
---

# fix(firecracker-host): name the host's environment the way the agent parses it

[#13387](https://github.com/macro-inc/macro/pull/13387), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

The host module's `environment` option took `develop` or `production` and passed it straight through as the agent's `ENVIRONMENT` and the Datadog `env` tag. The agent parses `ENVIRONMENT` with `macro_env`, which accepts only `prod`, `dev` and `local`, so a host configured for production fails at start. The Firecracker monitors also filter on `env:prod`, so they would never see it.

## Fix

- `nix/hosts/_nixos/firecracker-host.nix`: the option takes `local`, `dev` or `prod` (default `dev`), the names `macro_env` and the monitors use.
- `docs/guides/firecracker-host-provisioning.md`: the example uses `prod`.

The module parses, and the `firecracker-host` VM check evaluates. It sets `local`, which is unchanged. The repo contains no host configuration that sets `develop` or `production`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
