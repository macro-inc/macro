---
pr: 12054
title: "fix(firecracker_host): write the job labels the fleet dashboard selects"
date: 2026-11-24
area: "firecracker_host"
crates: []
paths:
  - "nix/hosts/_nixos/firecracker-host-test.nix"
  - "nix/hosts/_nixos/firecracker-host.alloy"
severity: user-facing
source: backfilled
---

# fix(firecracker_host): write the job labels the fleet dashboard selects

[#12054](https://github.com/macro-inc/macro/pull/12054), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

The Macro computers fleet dashboard selects `job="firecracker-host/host"` and `job="firecracker-host/computers"`. Alloy's exporters label their targets `job="integrations/<name>"`, and that label overrides `prometheus.scrape`'s `job_name`, as `infra/stacks/observability/README.md` already notes for the observability host. So once a host ships metrics, they land as `integrations/unix` and `integrations/cadvisor`, and the dashboard and its Host variable stay empty.

## Fix

- `nix/hosts/_nixos/firecracker-host.alloy`: a `discovery.relabel` per exporter sets `job` on the targets: `firecracker-host/host` and `firecracker-host/computers`.
- `nix/hosts/_nixos/firecracker-host-test.nix`: the Alloy subtest checks both relabelled targets carry those jobs (Alloy's component API, exports only).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `nix/hosts/_nixos/firecracker-host-test.nix`

## Prior art

_not recorded_
