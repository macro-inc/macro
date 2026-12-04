# firecracker_host

## What it is

The agent on each Firecracker host for Macro computers. It restores computers
from golden snapshots into jailed Firecracker processes and serves
`crates/firecracker_host_api` over mTLS to the control plane's
`FirecrackerFleet` (`crates/hosted_runtimes`). Incus hosts don't run it.

## How it works

Create takes a spare disk set or clones the golden's latest snapshot, grows the
drives, takes a netns slot, starts the jailer, loads the snapshot paused,
patches drives and MMDS (identity, enrollment), resumes and kicks
`macro-restore` over vsock. One record per computer lives on the durable disk;
startup and a 60 s upkeep (`src/inbound/upkeep.rs`) adopt live processes, settle
the rest and remove unrecorded jails. Moves between hosts (ZFS only, `[moves]`
config) replicate with `zfs send` rounds, then `adopt` on the target.

## Start here

- `src/inbound/axum_router.rs`: every route, generic over `HostOperations`;
  OpenAPI via `cargo run --bin firecracker_host_openapi`
  (`src/inbound/swagger.rs`); contract tests in `src/inbound/axum_router/test.rs`.
- `src/domain/power.rs`: state × action → steps.
- `src/domain/service.rs`: operations, locking, idempotency; `src/domain/service/`
  holds host info, enrollment, system disk swaps and memory pressure.
- `src/domain/service/reconcile.rs`: what each crash point leaves and how it is
  settled, one test per crash point in `src/domain/service/reconcile/test.rs`.
- `src/domain/moves.rs`: host-to-host moves.
- `src/outbound/jails.rs`, `src/outbound/network.rs`, `src/outbound/disks.rs`,
  `src/outbound/layout.rs`: jailer and Firecracker calls, netns and nftables,
  ZFS/XFS storage, durable disk layout.
- `src/domain/metrics.rs`: metric names, a contract with
  `infra/stacks/monitoring` monitors.

## Checks

- `cargo test -p firecracker_host`
- After changing an operation's steps or recovery: `crash-harness/run.sh` on a
  Firecracker host (see [crash-harness/README.md](crash-harness/README.md)). A
  new step between two saves gets a `CrashPoint` and a harness case.
- On a host: create, exec and destroy a computer (the NixOS module's test).

## Gotchas

- Every step that changes a computer saves its record first, flagging what was
  in flight (`start_pending`, `hibernating`, `guest_restore_pending`); a new
  crash point needs its flag and a `reconcile` test.
- A moving computer lives in `staging/<id>`, never `computers/<id>`, so a
  half-received record is never served; staged computers refuse `create`.
- The record names the booted system disk and keeps the previous one; startup
  deletes any system disk file the record doesn't name.
- A hibernation is published with one rename before the VM ends; one present
  while the VM ran on is stale and discarded.
- A golden's memory matches only its own rootfs: restore a golden only onto a
  fresh clone of it (`rootfs_never_booted`); later boots are cold or a wake.
- Chroot paths (`/rootfs.ext4`, `/home.ext4`, `/v.sock`, …) and drive
  `cache_type`/`discard` are baked into every snapshot; changing them
  invalidates every golden.
- Block cloning (`src/outbound/file_clone.rs`) and other whole-file work run on
  the blocking pool, never an async worker.
- The only swap is zram; any swap that can reach a disk fails the health check,
  stops the squeeze and sets `memory.swap.max` to 0.
- VMs live in `<unit>/vms` cgroups and outlive the agent: the unit needs
  `Delegate=yes`, `DelegateSubgroup=agent` and `KillMode=process`.
- Config is one TOML file written by `nix/hosts/_nixos/firecracker-host.nix`
  (`src/config.rs`); hosts have no Doppler or env-var config.
- `agentVersion` comes from `FIRECRACKER_HOST_COMMIT` at build time, set by the
  Nix package in `nix/tauri-desktop.nix`.

## Related

- Docs: `docs/architecture/firecracker-computers.md` ·
  `docs/architecture/firecracker-computers-security.md`
- `crates/hosted_runtimes/AGENTS.md` · `crates/firecracker_host_api/`
