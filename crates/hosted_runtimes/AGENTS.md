# hosted_runtimes

Macro computers: hosted VMs a team gets, each running macrod; nothing here bills.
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
- `Failure::HostLost` never counts toward `MAX_FIRST_START_FAILURES`.
  Purchases land only on `admitting` hosts. The agents worker runs only with
  `COMPUTERS_AGENT_EFFECTS=true`.
- Both fleets run the runtime updater as root (`exec_as_root`,
  `docker exec -u 0`), and only it.
- `Effect::DeliverAgent` first installs the desired runtime
  (`desired_release` via `DesiredFirstRuntime`, `Fleet::install_first_runtime`, the updater's
  `submit-install`; span `computer.agent.first_runtime`), so a new agent's
  first wake runs it, and records it as `runtime_version`
  (`record_first_runtime`) so the rollout leaves it alone. It never fails the
  hand-off.
- `runtime_version` is written only with the outcome that applied it
  (`finish_runtime_update`, same transaction, computer row first, or a new
  computer's first install, `record_first_runtime`, only while unset) and cleared
  by `record_image`, `rollback_failed` and `forget_runtime_version`. Every
  terminal update outcome stamps `finished_at`.
- The desired runtime (`runtime_admin`) is the default channel's target.
- Channel storage never checks catalog versions (`ChannelAdmin` does). Passes write
  (`promote_candidate`/`halt`) only while unpaused and unchanged. `follow_newest`
  picks the major's newest release (`followed` span); `max_unavailable` is stored only.
- A pass holds the transaction advisory lock `release-rollout:<channel>`, and
  the update claim tries the same key; S3 calls never run under it.
- A pause pages once: `mark_pause_notified` first; only the marking replica
  logs. Halting evidence older than `resumed_at` is ignored.
- A bundle runs only if `valid` against the deployment's
  `TeammateRuntimeBucketUrl` origin, the one enrollment and the updater accept.
- Use `COMPUTER_SPEC`, never `agent_harness`'s `SandboxSize`. Guest claims take the
  enrollment guard; `RevokeHarness` revokes `mgc_`.
