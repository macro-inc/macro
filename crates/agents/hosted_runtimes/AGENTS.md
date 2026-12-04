# hosted_runtimes

## What it is

Macro computers: hosted VMs a team gets, each running macrod so it shows up
in Settings → Runtimes like a paired machine. Computers are free for teams
on a paid plan: nothing here charges or bills. This crate owns the computer
lifecycle, capacity, purchases and the fleet ports.

## How it works

`domain::lifecycle::transition(state, event, context)` is pure; `ComputerRepo::apply`
locks the row, runs it and stores state, outbox effects and timers in one
transaction. Workers run the effects: agent take-backs in
authentication_service, fleet effects and timers in agent_harness_service.
The full system (rollout, configuration, capacity, enrollment, setup
tracing) is in
[docs/architecture/macro-computers.md](../../../docs/architecture/macro-computers.md);
read it before changing behaviour.

## Start here

- `core/src/lifecycle.rs` + `lifecycle/test.rs`: states, events, effects, invariants.
- `core/src/service.rs`: the team-facing `ComputerService` (purchase, offer_for, list, power, retry, release). A purchase checks `ports::PaidPlan` (a team on a trial or without a subscription is refused), reserves capacity and converts the reservation at once. `offer_for` gives the one computer on sale, its specs and whether it is sold out. `list` (and usage) leaves out released computers (`Phase::Destroying`, terminal), so a removed teammate's computer is gone for its team; the row stays.
- `core/src/enrollment.rs`: the first-boot contract with `macrod enroll`.
- `core/src/agent_redelivery.rs` + `core/src/operator/agent_redelivery.rs`:
  an operator handing a running agent teammate its environment again
  (`AgentRedeliveries`, refused unless running, macrod connected, unheld and
  past the agent's first start), through `Harnesses::redeliver_agent`; span
  `computer.agent.redeliver`.
- `core/src/image.rs`: versioned images and the root/data disk split.
- `core/src/spec.rs`: `COMPUTER_SPEC`, the one computer every purchase
  buys, its vCPUs, memory, root and `/home` disks and units written out; tests
  pin them to the fleet's derivations. Rows bought at the former Large and XL
  sizes keep their saved resources.
- `core/src/operator.rs`: the control plane (fleet effects, timers, reconcile,
  macrod presence, an operator's `retry`); wired in `services/agent_harness_service/src/computers.rs`.
- `inbound/src/axum_router.rs`: `/team/computers*`, mounted by
  authentication_service.
- `outbound/src/pg/agents.rs`: `ComputerAgents`, also alone as
  `PgComputerAgents`, which implements harnesses' `ComputerTeamAgents` so
  harness listings mark an agent teammate's computer.
- `outbound/src/`: Postgres repo, `FirecrackerFleet` (the Firecracker host
  agent, `crates/clients/firecracker_host_api`), dev-only `DockerFleet`,
  `ConfiguredFleet` (one host's fleet) and `HostFleets` (the `ports::Fleets`
  the operator drives: a `FirecrackerFleet` per host row with an endpoint,
  or the local Docker home host).
- `core/src/operator/`: `hosts.rs` (home registration, per-host fleets,
  reconcile, and the guest image from the same fleet lookup for tracing)
  and `effects.rs` (the effect pass: each host's effects in lease
  order, `max_concurrent_starts` at a time).
- `core/src/overcommit.rs` (+ `overcommit/`): pure per-host capacity,
  admission (allocation + fresh memory report + pending starts), relief
  (idlest guests to hibernate) and guest idleness. `core/src/operator/relief.rs`
  runs it: the overcommit pass, hibernation and wakes. Storage:
  `outbound/src/pg/admission.rs` and `pg/hosts.rs`; ports:
  `core/src/ports/overcommit.rs`. Settings and live tuning:
  [overcommit runbook](../../../docs/runbooks/computer-overcommit.md).
- `core/src/usage.rs`: the CPU and memory graphs in Settings. The
  overcommit pass keeps one reading per running computer per minute
  (`operator/relief.rs` `record_usage`, from the same host answer; it never
  fails the pass) in `hosted_runtime_usage_sample` (`outbound/src/pg/usage.rs`,
  port `ports/usage.rs`), pruned after 25 hours; `history` turns readings
  into the 96 15-minute points `GET /team/computers/usage` answers. Readings
  hold the cgroup's CPU counter, so CPU is its growth between two readings
  of one run (absent on a run's first reading; memory is on every reading).
  Memory is what only the computer holds (`anon` + swap), not what it shares
  with its image; a host agent that reports no swap gives no reading.
- `core/src/moves.rs` + `core/src/operator/moves.rs`: moving a computer to
  another host (seed rounds while it runs, cutover, flip, verify, rollback),
  advanced by the move pass. The agents copy the ZFS dataset between
  themselves; `flip` (`outbound/src/pg/moves.rs`) points `host_id` at the new host
  and applies `Event::Moved` in one transaction. While a cutover or rollback
  holds a computer, reconcile skips it and its fleet effects wait; an open
  move counts the computer on both hosts in the held-capacity CTEs.
- `core/src/image_upgrade.rs` + `core/src/operator/image_upgrade.rs`: an
  operator's image upgrade of named computers (stage on their hosts, then a
  fresh system disk per idle computer, a batch at a time; rollback and pause
  when macrod does not come back), advanced by the upgrade pass (dev only,
  `agent_harness_service`). One unfinished upgrade at a time, leased by one
  replica; computers under way are held like a move's. Recorded by the
  `image-upgrade` binary (`cli/src/bin/image_upgrade.rs`, feature
  `image-upgrade-cli`), which the Firecracker image rollout workflow runs.
- Goldens: staging an upgrade also stages on every admitting Firecracker
  host (`operator/hosts.rs` `admitting_firecracker_hosts`) and has each
  build the image's golden for every shape in
  `image_upgrade::new_computer_shapes` and of its upgraded computers (`HostImages::golden`/`build_golden`;
  the Docker fleet's are always ready); a host counts staged only once
  they are ready, and a failed build fails the upgrade.
  `core/src/operator/goldens.rs` (`ensure_goldens`, the harness's goldens
  pass) keeps the goldens of the images `with_golden_images` names ready on
  those hosts, building any absent one (a failed one is logged, not
  rebuilt).

- `core/src/runtime_update.rs` and `core/src/operator/runtime_update.rs`:
  the dev-only single-teammate runtime update, queued by the
  `agent-runtime-update` CLI. The Postgres lease holds the computer against
  moves and image upgrades while the host's fixed guest updater runs.
  Repeated failed settlement probes past the deadline leave a recovery
  hold that a successful image upgrade clears.
  The controller (`outbound/src/configured_fleet/runtime_update.rs`) reads the
  updater's stdout as it streams: each `macro-agent-runtime-phase=` line
  opens or closes a `computer.runtime_update.<phase>` span under
  `computer.runtime_update.guest`, and the drain and restart starts reach
  the operator as `RuntimeUpdateProgress`, which stamps `fenced_at` and
  `restarted_at` under the lease. `ComputerService::agent_online` stamps
  `back_online_at` and emits `computer.runtime_update.back_online`
  (`unavailable_ms`, `offline_ms`); see the
  [rollout runbook](../../../docs/runbooks/firecracker-computers-rollout.md).
- `core/src/runtime_release.rs`, port `ports/runtime_releases.rs`
  (`RuntimeReleaseCatalog`: `list_versions`, `get`, `newest_in_major` by SemVer,
  prereleases excluded) and
  `outbound/src/runtime_release_catalog.rs` (S3): the read side of the teammate
  runtime release catalog, `agent-runtime-bundles/releases/<version>.json`,
  which the Teammate runtime release workflow writes. Malformed records are
  skipped with a warning. Not wired into a service yet; bucket and region
  are constructor arguments.
- `core/src/release_channel.rs`, port `ports/release_channels.rs`
  (`ReleaseChannels`), adapter `outbound/src/pg/release_channels.rs`
  (`PgReleaseChannels`), fake `core/src/fakes/release_channels.rs`: teammate
  runtime release channels, rows in each environment's `release_channel`
  (none seeded; with none, nothing rolls), each computer's
  `hosted_runtime.runtime_channel` (NULL: the default channel) and
  `runtime_version` (NULL: the image's runtime). A channel's major is
  fixed; its candidate becomes its target only through `promote_candidate`;
  storage never checks a version against the release catalog, so callers
  of `set_candidate` and `promote_candidate` do;
  `mark_pause_notified` names the pause it paged about (`paused_at`);
  `BatchPlan::batch_sizes` splits computers by cumulative percent. Written
  by the `release-channel` binary (`cli/src/bin/release_channel.rs`, feature
  `release-channel-cli`; writes need `--yes`); no operator acts on
  channels yet. See the
  [rollout runbook](../../../docs/runbooks/firecracker-computers-rollout.md).

## Scope

- Owns: computer rows, hosts, outbox, timers, lifecycle, the computer spec.
- Not here: harness rows and pairing → `crates/agents/harnesses`; the subscription's
  seat logic → `crates/accounts/teams`; macrod enrollment → `crates/agents/macrod`.
- The computer spec is this crate's own; do not reuse `agent_harness`'s `SandboxSize`.

## Boundaries

- Depends on: `firecracker_host_api`, `pinned_tls` (fleets),
  `aws-sdk-s3` via `macro_aws_config` (the release catalog),
  `feature_flags` (rollout),
  `entity_access`, `macro_authorization`; with `outbound`, `harnesses` (its
  repository for Claude logins, never its tables).
- Used by: authentication_service (routes, reservation confirm and agents workers), agent_harness_service
  (operator, harnessd), `coding_agent_worker` (enrollment).

## Checks

- `cargo test -p hosted_runtimes_core -p hosted_runtimes_inbound -p hosted_runtimes_outbound -p hosted_runtimes_cli` (`SQLX_OFFLINE` unset for DB tests).
- `cargo run -p hosted_runtimes_cli --example firecracker_fleet_smoke -- …` drives
  create → exec → power → destroy against a Firecracker host agent.
- With `macro-box:latest` loaded, run the Docker isolation regression with
  `cargo test -p hosted_runtimes_outbound listing_cannot_expose_another_fleets_containers_to_reconciliation -- --ignored`.
- With `busybox:latest` pulled, run the Docker exec regression with
  `cargo test -p hosted_runtimes_outbound exec_streams_stdin_to_stdout_and_reports_the_exit_code -- --ignored`.

## Gotchas

- Timers are never cancelled: `transition` ignores events that no longer apply,
  so a new state must guard every timer event it can receive.
- Each computer's effects run strictly in outbox order (`lease_effects` leases
  only a computer's oldest effect per worker).
- A pool timeout is `ports::StorageUnavailable`
  (`ComputerError::is_storage_unavailable`): passes skip the tick and effects
  keep their attempts. Never count it as an effect failure.
- Rollout from billed computers: replicas of the billed code read rows this
  code writes, so `outbound/src/pg/rollout.rs` writes every computer as comped
  (`comp_reason = 'free'`, a `billing` and `billing_changed_at` in the state
  JSON) and `due_timers` skips the timer kinds only billed code schedules.
  New code ignores those fields. Remove the shim with the follow-up drop
  migration once no billed replica runs.
- `PageOperator` is the log event `computer needs an operator` (error level);
  alerts key on it.
- `NotifySetup` tells the buyer how first setup ended through the
  `ports::SetupNotices` port (adapter: team_agents
  `crates/agents/team_agents/outbound/src/setup_notices.rs`): `Ready` on the first macrod connection,
  `Failed` on each give-up before it (keyed by `failed_at`, so a retried
  attempt notifies again). It never fails the computer when it cannot be sent.
  `SetupNotice.agent` names the agent teammate an agent computer runs
  (`ComputerAgents::agent_of`), so the adapter can tell its inviter by name;
  for such a computer the adapter skips `Ready`, which the agent's own
  online report sends instead.
- The operator leases fleet effects and timers only for the hosts it drives
  (`ports::HostScope::Only`: the local home host, or every host row with a
  connection); passes that act on every computer use `HostScope::Every`. Purchases land only on
  admitting hosts (`hosted_runtime_host.admitting`).
- First start: until setup completes, and for an agent computer until its
  agent reports online (`ComputerState::awaiting_agent`, cleared by
  `Event::AgentOnline` from team_agents, which also stamps
  `setup_completed_at`, so an agent computer never offers the person's guided
  setup; each macrod connection meanwhile
  queues `Effect::DeliverAgent`, which hands the agent over the runtime bus to
  the replica holding macrod's socket; `TimerKind::AgentStartDue` gives it
  `AGENT_START_DEADLINE` after macrod connects, then fails it with
  `Failure::AgentNotStarted`; a macrod that declared no `apply-agent`
  capability when it dialed applies `Event::MacrodConnectedWithoutAgentHandOff`
  instead, which fails it at once with `Failure::AgentUnsupported` and pages).
  An `AgentOnline` after the deadline recovers the computer (`Running`,
  failure cleared); see the recovery rules in the architecture doc.
  A give-up during the first start counts in `first_start_failures`, except
  `Failure::HostLost` (a host outage is not the computer's failure); the first
  leaves the computer for a team retry, the second
  (`MAX_FIRST_START_FAILURES`) releases it (Destroy), queues
  `Effect::UndoAgentInvite` (agents worker), and notifies
  `SetupOutcome::Released`.
- The agents worker (`ComputerService::run_agent_effects`, run by
  authentication_service with team_agents as `ports::AgentInvites`, only with
  `COMPUTERS_AGENT_EFFECTS=true`) retries
  with `AGENT_UNDO_BACKOFF` and gives up after `MAX_AGENT_ATTEMPTS` with the error
  log `agent invite undo abandoned`; an alert keys on it
  (`infra/stacks/monitoring/monitors/computers.ts`).
- Each host's capacity comes from its own row (NOT NULL settings, measured
  defaults); registration only reports hardware (`HostRegistration`: vCPUs and
  memory), and recomputes the row's units from its settings.
- Admission fails closed: a host without a fresh memory report (30 s by
  default; the overcommit pass reports every 10 s) admits nothing. A
  hibernated computer is `Running` to the lifecycle; only
  `hosted_runtime.hibernated_at` and the fleet's power state say it sleeps.
  Anything that execs into guests must skip hibernated ones
  (`awake_computers` does).
- Two kinds of "idle", two owners: relief's idle (hibernation) is this
  crate's (`overcommit::ActivityTracker`: under 10 % of a vCPU between passes
  for `minimum_idle_seconds`, and no agent session with a turn running or
  queued); the zram squeeze's idle is the host agent's (guest CPU quiet for
  30 minutes, `services/firecracker_host_service`). Neither reads the other's.
- Keep `#![deny(missing_docs)]` and document every public item tersely (CS-54).

## Related

- Docs: [Macro computers](../../../docs/architecture/macro-computers.md) ·
  [setup trace runbook](../../../docs/runbooks/computer-setup-traces.md) ·
  [overcommit runbook](../../../docs/runbooks/computer-overcommit.md) ·
  Skill: `cloud-storage-hexagonal-architecture`
