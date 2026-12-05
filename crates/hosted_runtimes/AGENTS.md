# hosted_runtimes

Macro computers: hosted VMs a team gets, each running macrod (a person's) or the
teammate guest daemon (an agent's, `domain::guest`); nothing here bills.
`domain::lifecycle::transition` is pure; `ComputerRepo::apply` locks the row and
stores state, outbox effects and timers in one transaction. Read [Macro
computers](../../docs/architecture/macro-computers.md) first, and the [rollout
runbook](../../docs/runbooks/firecracker-computers-rollout.md) for release
channels, the release rollout and runtime updates.

## Checks

- `cargo test -p hosted_runtimes`; `--ignored` tests need `macro-box:latest` or
  `busybox:latest` loaded; `--example firecracker_fleet_smoke` needs a host agent.

## Gotchas

- Timers are never cancelled: a new state must guard every timer event it can
  receive. A computer's effects run strictly in outbox order.
- A pool timeout is `ports::StorageUnavailable`: skip the tick, never count it
  as an effect failure.
- Billed replicas may still read these rows: `outbound/pg/rollout.rs` writes
  computers as comped; drop that shim only with its follow-up migration.
- Alerts key on log text: `computer needs an operator`, `agent invite undo
  abandoned`, `rollout.halted = true` (`monitoring/monitors/computers.ts`).
- Admission fails closed without a fresh memory report. A hibernated computer
  is `Running`: guest execs skip it (`awake_computers`), else `is_not_running`.
- An open move, image upgrade or runtime-update lease holds a computer against
  reconcile and the others. The operator leases effects only for hosts it
  drives; a rollout pass starts updates only on those hosts too.
- `Failure::HostLost` never counts toward `MAX_FIRST_START_FAILURES`; purchases
  land on `admitting` hosts; agents worker needs `COMPUTERS_AGENT_EFFECTS=true`.
- Root exec only restarts a missing daemon (`daemon_restart`); runtime updates
  go over the guest socket (`HostFleets::with_guest_commands`).
- `runtime_version` is written only with the outcome that applied it
  (`finish_runtime_update`, same transaction, computer row first) and cleared
  by `record_image`, `rollback_failed` and `forget_runtime_version`. Every
  terminal update outcome stamps `finished_at`.
- The desired runtime (`runtime_admin`) is the default channel's target;
  `host_admin`, `computer_admin`: hosts, computers. A guest with no runtime installs the
  desired one (`desired_bundle`) before its agent's hand-off.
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
