# hosted_runtimes

## What it is

Macro computers: hosted VMs a team gets, each running macrod so it shows up
in Settings → Runtimes like a paired machine. Computers are free for teams on
a paid plan; nothing here bills. `domain::lifecycle::transition` is pure;
`ComputerRepo::apply` locks the row, runs it and stores state, outbox effects
and timers in one transaction, and service workers run the effects. Read
[Macro computers](../../docs/architecture/macro-computers.md) before changing
behaviour.

## Start here

- `src/domain/lifecycle.rs` (+ `lifecycle/test.rs`): states, events, effects.
- `src/domain/service.rs`: `ComputerService`, the team-facing use cases.
- `src/domain/operator.rs` (+ `operator/`): the control plane, wired in
  `services/agent_harness_service/src/computers.rs`.
- `src/domain/overcommit.rs`: per-host capacity, admission and hibernation.
- `src/domain/spec.rs`: `COMPUTER_SPEC`, the one computer every purchase buys.
- `src/inbound/axum_router.rs`: `/team/computers*`, mounted by
  authentication_service.
- `src/outbound/`: Postgres repo and the Firecracker, Docker and host fleets.

## Scope

- Owns: computer rows, hosts, outbox, timers, lifecycle, the computer spec,
  release channels and the `image-upgrade`/`release-channel` CLIs.
- Not here: harness rows and pairing → `crates/harnesses`; seats →
  `crates/teams`; macrod enrollment → `crates/coding_agent_worker`.

## Boundaries

- Depends on: `firecracker_host_api`, `pinned_tls`, `feature_flags`,
  `entity_access`, `macro_authorization`, `harnesses` (its repository, never
  its tables).
- Used by: authentication_service, agent_harness_service, `coding_agent_worker`.

## Checks

- `cargo test -p hosted_runtimes`
- `cargo run -p hosted_runtimes --example firecracker_fleet_smoke -- …`
  against a Firecracker host agent.
- With `macro-box:latest` loaded: `cargo test -p hosted_runtimes
  listing_cannot_expose_another_fleets_containers_to_reconciliation -- --ignored`.
- With `busybox:latest` pulled: `cargo test -p hosted_runtimes
  exec_streams_stdin_to_stdout_and_reports_the_exit_code -- --ignored`.

## Gotchas

- Timers are never cancelled: `transition` ignores events that no longer
  apply, so a new state must guard every timer event it can receive.
- A computer's effects run strictly in outbox order (`lease_effects` leases
  only its oldest effect).
- A pool timeout is `ports::StorageUnavailable`: passes skip the tick and
  effects keep their attempts. Never count it as an effect failure.
- Billed replicas may still read these rows: `outbound/pg/rollout.rs` writes
  every computer as comped and `due_timers` skips billed-only timer kinds.
  Drop that shim only with its follow-up migration.
- Alerts key on log text: `computer needs an operator` (`PageOperator`) and
  `agent invite undo abandoned` (`infra/stacks/monitoring/monitors/computers.ts`).
- Admission fails closed: a host without a fresh memory report admits nothing.
  A hibernated computer is `Running` to the lifecycle, so anything that execs
  into guests must skip hibernated ones (`awake_computers` does).
- Relief's idle (hibernation, `overcommit::ActivityTracker`) and the host
  agent's zram idle (`services/firecracker_host_service`) are separate; neither
  reads the other.
- An open move or image upgrade holds a computer: reconcile skips it and its
  fleet effects wait. An open move counts it on both hosts.
- The operator leases effects only for hosts it drives (`HostScope::Only`);
  purchases land only on `hosted_runtime_host.admitting` hosts.
- `Failure::HostLost` never counts toward `MAX_FIRST_START_FAILURES`; the
  second other first-start failure releases the computer.
- The agents worker runs only with `COMPUTERS_AGENT_EFFECTS=true`.
- Release channel storage never checks versions against the release catalog;
  callers of `set_candidate` and `promote_candidate` must.
- Use this crate's spec, never `agent_harness`'s `SandboxSize`.

## Related

- Docs: [setup traces](../../docs/runbooks/computer-setup-traces.md) ·
  [overcommit](../../docs/runbooks/computer-overcommit.md) ·
  [rollout](../../docs/runbooks/firecracker-computers-rollout.md) ·
  Skill: `cloud-storage-hexagonal-architecture`
