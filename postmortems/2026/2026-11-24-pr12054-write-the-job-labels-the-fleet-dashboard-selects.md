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
source: enriched
---

# fix(firecracker_host): write the job labels the fleet dashboard selects

[#12054](https://github.com/macro-inc/macro/pull/12054), merged 2026-11-24.

## Symptom

The fleet metrics dashboard and its Host selector could stay empty after exporters began sending data.

## Root cause

Alloy's exporter target labels overrode the scrape jobs' configured names, and the dashboard selected the configured names.

## Fix

Relabel both Unix and container exporter targets in `nix/hosts/_nixos/firecracker-host.alloy`. Scrape the relabeled targets with the job names used by the dashboard.

## How it was found

_not recorded_

## Prevention

`nix/hosts/_nixos/firecracker-host-test.nix` checks both relabeled jobs in Alloy's component API.

## Prior art

None found.
