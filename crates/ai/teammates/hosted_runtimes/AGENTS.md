# hosted_runtimes

Macro computers: hosted VMs (macrod, or an agent's `guest` daemon); unbilled.
`lifecycle::transition` is pure; `ComputerRepo::apply` locks the row and
stores state, outbox effects and timers in one transaction. Read [Macro
computers](../../../../docs/architecture/macro-computers.md) first, and the [rollout
runbook](../../../../docs/runbooks/firecracker-computers-rollout.md) for release
channels, rollouts and runtime updates. Layers: core/inbound/outbound/cli.

## Checks

- `cargo test -p 'hosted_runtimes_*'`; `--ignored` needs `macro-box:latest` or
  `busybox:latest` loaded; `--example firecracker_fleet_smoke` needs a host agent.

## Gotchas

- Timers are never cancelled: a new state must guard every timer event it can
  receive. Effects run strictly in outbox order.
- A pool timeout is `ports::StorageUnavailable`: skip the tick, never count it
  as an effect failure.
- Billed replicas may still read rows: `outbound/src/pg/rollout.rs` writes
  computers as comped; drop the shim only with its migration.
- Alerts key on log text: `computer needs an operator`, `agent invite undo
  abandoned`, `rollout.halted = true` (`monitoring/monitors/computers.ts`).
- Admission fails closed without a fresh memory report. A hibernated computer
  is `Running`: guest execs skip it (`awake_computers`), else `is_not_running`.
- An open move, image upgrade or runtime-update lease holds a computer against
  reconcile and the others. The operator leases effects only for hosts it
  drives; a rollout pass starts updates only on those hosts too.
- `Failure::HostLost` never counts toward `MAX_FIRST_START_FAILURES`; purchases
  land on `admitting` hosts; agents worker needs `COMPUTERS_AGENT_EFFECTS=true`.
- Root exec only restarts a daemon; runtime updates use the guest socket.
- What runs (`runtime_bundle`/`_digest`/`_version`): set by
  `finish_runtime_update`, `record_first_runtime`; cleared by `record_image`,
  rollback failure, `forget_runtime_version`. Rollouts match bundles,
  skip tries before `image_changed_at`; outcomes set `finished_at`.
- The desired runtime (`runtime_admin`) is the default channel's target;
  `host_admin`, `computer_admin`: hosts, computers.
- Only `runtime_publish` (feature `release-bucket`) writes releases, with CI's
  key; never delete or edit a release or contract (newest = read keys).
- Only `ChannelAdmin` checks catalog versions. Passes write only while unpaused
  and unchanged; `follow_newest` picks the major's newest (`followed` span).
- A pass holds the transaction advisory lock `release-rollout:<channel>`, and
  the update claim tries the same key; S3 calls never run under it.
- A pause pages once (`mark_pause_notified` first, marking replica logs);
  halting evidence older than `resumed_at` is ignored.
- A bundle runs only if `valid` against `TeammateRuntimeBucketUrl`'s origin.
- Use `COMPUTER_SPEC`, never `agent_harness`'s `SandboxSize`. Guest claims take the
  enrollment guard; `RevokeHarness` revokes `mgc_`.
- An agent's `Enrollment` carries a guest secret and no harness pairing
  (`EnrollmentClaim`); its fleet `claimed` check is the guest claim.
