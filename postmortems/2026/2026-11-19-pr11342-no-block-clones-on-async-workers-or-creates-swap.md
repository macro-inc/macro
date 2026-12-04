---
pr: 11342
title: "fix(firecracker_host): no block clones on async workers or creates, swap only in RAM"
date: 2026-11-19
area: "firecracker_host"
crates:
  - "firecracker_host"
paths:
  - "docs/architecture/firecracker-computers.md"
  - "docs/guides/firecracker-host-provisioning.md"
  - "docs/runbooks/firecracker-computers-rollout.md"
  - "nix/hosts/_nixos/firecracker-host-test.nix"
  - "nix/hosts/_nixos/firecracker-host.nix"
  - "services/firecracker_host/AGENTS.md"
  - "services/firecracker_host/crash-harness/lib.sh"
  - "services/firecracker_host/src/domain/ports.rs"
  - "services/firecracker_host/src/domain/service.rs"
  - "services/firecracker_host/src/domain/service/pressure.rs"
  - "services/firecracker_host/src/domain/service/pressure/test.rs"
  - "services/firecracker_host/src/domain/service/test.rs"
  - "services/firecracker_host/src/domain/service/upkeep.rs"
  - "services/firecracker_host/src/inbound/upkeep.rs"
  - "services/firecracker_host/src/main.rs"
  - "services/firecracker_host/src/outbound/disks.rs"
  - "services/firecracker_host/src/outbound/disks/test.rs"
  - "services/firecracker_host/src/outbound/file_clone.rs"
  - "services/firecracker_host/src/outbound/file_clone/test.rs"
  - "services/firecracker_host/src/outbound/jails.rs"
  - "services/firecracker_host/src/outbound/jails/golden_build.rs"
  - "services/firecracker_host/src/outbound/jails/machines.rs"
  - "services/firecracker_host/src/outbound/probe.rs"
  - "services/firecracker_host/src/outbound/probe/test.rs"
  - "services/firecracker_host/src/outbound/zfs.rs"
  - "services/firecracker_host/src/outbound/zfs/test.rs"
severity: user-facing
source: enriched
---

# fix(firecracker_host): no block clones on async workers or creates, swap only in RAM

[#11342](https://github.com/macro-inc/macro/pull/11342), merged 2026-11-19.

## Symptom

Creating a computer could stall unrelated host requests for several seconds. The host also accepted swap configurations that could page VM memory to disk.

## Root cause

Spare pool refill block-cloned a large home disk template on a Tokio worker, and the startup guard checked only the presence of swap.

## Fix

Prepare home disk variants in the golden dataset and create via dataset clones. Run remaining block clone operations on the blocking pool and enforce the supported swap and filesystem startup configuration.

## How it was found

A profiler captured a Tokio worker in the ZFS clone path during the runtime stall.

## Prevention

Updated `firecracker_host/src/outbound/file_clone/test.rs`, `outbound/disks/test.rs`, and host probe and memory pressure coverage.

## Prior art

None found.
