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
source: backfilled
---

# fix(firecracker_host): no block clones on async workers or creates, swap only in RAM

[#11342](https://github.com/macro-inc/macro/pull/11342), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

- **Runtime stalls.** After every create, the agent refilled its spare disk sets by block-cloning a 68 GiB empty `/home` template (`copy_file_range`) on a tokio worker. That stalled the whole runtime for 2-10 s: a 404 lookup took 3.5 s and a create's PUT 9.7 s, while the launch itself took 1.4 s. perf caught a tokio worker inside `zfs_clone_range`.
- **Block cloning on the create path.** That same template copy meant creates used ZFS block cloning, although the design is dataset clones only. The startup checks also left gaps: only the NixOS module checked the OpenZFS version and `zfs_bclone_wait_dirty`.
- **No real swap guard.** No host configured swap, so the memory squeeze had nothing to swap to. The swap check only asked for `SwapTotal > 0`, so a swap file or partition passed it, and kernel reclaim or the squeeze could push guest memory to disk.

## Fix

```
before:  create ── zfs clone golden@built ── copy_file_range(templates/home-68g.ext4) ──> home.ext4   (on an async worker)
after:   create ── zfs clone golden@homes-<ts>   (the snapshot already holds home-<gib>g.ext4 per sold size)
                   └─ keep home-<mine>g.ext4 as home.ext4 (new UUID), delete the other sizes
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `nix/hosts/_nixos/firecracker-host-test.nix`

## Prior art

_not recorded_
