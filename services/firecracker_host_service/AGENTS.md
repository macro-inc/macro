# firecracker_host

The agent on each Firecracker host for Macro computers: restores computers from
golden snapshots into jailed Firecracker processes and serves its only API,
gRPC (`firecracker_host_rpc`), over mTLS on `listen` to `FirecrackerFleet`
([hosted_runtimes](../../crates/ai/teammates/hosted_runtimes/AGENTS.md)) and
`firecracker-host client`. Incus hosts don't run it. `reconcile.rs` lists what
each crash point leaves and how it is settled. Docs: [Firecracker
computers](../../docs/architecture/firecracker-computers.md), [security](../../docs/architecture/firecracker-computers-security.md).

## Checks

- `cargo test -p firecracker_host` (gRPC contract test: `inbound/grpc/test.rs`)
- After changing an operation's steps or recovery: `crash-harness/run.sh` on a
  Firecracker host ([crash harness](crash-harness/README.md)). A new step
  between two saves gets a `CrashPoint` and a harness case.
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
- `DeleteGolden` refuses on its own checks (computers on the key, a
  build under way, ZFS clones via `zfs destroy` without `-R`); never trust
  the control plane's verdict or add `-R`.
- Chroot paths (`/rootfs.ext4`, `/home.ext4`, `/v.sock`, …) and drive
  `cache_type`/`discard` are baked into every snapshot; changing them
  invalidates every golden.
- Block cloning (`src/outbound/file_clone.rs`) and other whole-file work run on
  the blocking pool, never an async worker.
- The only swap is zram; any swap that can reach a disk fails the health check,
  stops the squeeze and sets `memory.swap.max` to 0.
- Readiness is `grpc.health.v1`: upkeep reports `HostControl` serving only
  while health checks pass.
- VMs live in `<unit>/vms` cgroups and outlive the agent: the unit needs
  `Delegate=yes`, `DelegateSubgroup=agent` and `KillMode=process`.
- Config is one TOML file written by `nix/hosts/_nixos/firecracker-host.nix`;
  hosts have no Doppler or env-var config. `agentVersion` comes from
  `FIRECRACKER_HOST_COMMIT`, set by the Nix package in `nix/tauri-desktop.nix`.
- `src/domain/metrics.rs` metric names are a contract with
  `infra/stacks/monitoring` monitors.
