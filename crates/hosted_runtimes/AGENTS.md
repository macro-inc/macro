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
[docs/architecture/macro-computers.md](../../docs/architecture/macro-computers.md);
read it before changing behaviour.

## Start here

- `src/domain/lifecycle.rs` + `lifecycle/test.rs`: states, events, effects, invariants.
- `src/domain/service.rs`: the team-facing `ComputerService` (purchase, offer_for, list, power, retry, release). A purchase checks `ports::PaidPlan` (a team on a trial or without a subscription is refused), reserves capacity and converts the reservation at once. `offer_for` gives the one computer on sale, its specs and whether it is sold out. `list` (and usage) leaves out released computers (`Phase::Destroying`, terminal), so a removed teammate's computer is gone for its team; the row stays.
- `src/domain/enrollment.rs`: the first-boot contract with `macrod enroll`.
- `src/domain/agent_redelivery.rs` + `src/domain/operator/agent_redelivery.rs`:
  an operator handing a running agent teammate its environment again
  (`AgentRedeliveries`, refused unless running, macrod connected, unheld and
  past the agent's first start), through `Harnesses::redeliver_agent`; span
  `computer.agent.redeliver`.
- `src/domain/image.rs`: versioned images and the root/data disk split.
- `src/domain/spec.rs`: `COMPUTER_SPEC`, the one computer every purchase
  buys, its vCPUs, memory, root and `/home` disks and units written out; tests
  pin them to the fleet's derivations. Rows bought at the former Large and XL
  sizes keep their saved resources.
- `src/domain/operator.rs`: the control plane (fleet effects, timers, reconcile,
  macrod presence, an operator's `retry`); wired in `services/agent_harness_service/src/computers.rs`.
- `src/inbound/axum_router.rs`: `/team/computers*`, mounted by
  authentication_service.
- `src/outbound/pg/agents.rs`: `ComputerAgents`, also alone as
  `PgComputerAgents`, which implements harnesses' `ComputerTeamAgents` so
  harness listings mark an agent teammate's computer.
- `src/outbound/`: Postgres repo, `FirecrackerFleet` (the Firecracker host
  agent, `crates/firecracker_host_api`), dev-only `DockerFleet`,
  `ConfiguredFleet` (one host's fleet) and `HostFleets` (the `ports::Fleets`
  the operator drives: a `FirecrackerFleet` per host row with an endpoint,
  or the local Docker home host). Both fleets run the runtime updater as
  root (`exec_as_root`, `docker exec -u 0`), and only it.
- `src/domain/operator/`: `hosts.rs` (home registration, per-host fleets,
  reconcile, and the guest image from the same fleet lookup for tracing)
  and `effects.rs` (the effect pass: each host's effects in lease
  order, `max_concurrent_starts` at a time).
- `src/domain/overcommit.rs` (+ `overcommit/`): pure per-host capacity,
  admission (allocation + fresh memory report + pending starts), relief
  (idlest guests to hibernate) and guest idleness. `src/domain/operator/relief.rs`
  runs it: the overcommit pass, hibernation and wakes. Storage:
  `src/outbound/pg/admission.rs` and `pg/hosts.rs`; ports:
  `src/domain/ports/overcommit.rs`. Settings and live tuning:
  [overcommit runbook](../../docs/runbooks/computer-overcommit.md).
- `src/domain/usage.rs`: the CPU and memory graphs in Settings. The
  overcommit pass keeps one reading per running computer per minute
  (`operator/relief.rs` `record_usage`, from the same host answer; it never
  fails the pass) in `hosted_runtime_usage_sample` (`outbound/pg/usage.rs`,
  port `ports/usage.rs`), pruned after 25 hours; `history` turns readings
  into the 96 15-minute points `GET /team/computers/usage` answers. Readings
  hold the cgroup's CPU counter, so CPU is its growth between two readings
  of one run (absent on a run's first reading; memory is on every reading).
  Memory is what only the computer holds (`anon` + swap), not what it shares
  with its image; a host agent that reports no swap gives no reading.
- `src/domain/moves.rs` + `src/domain/operator/moves.rs`: moving a computer to
  another host (seed rounds while it runs, cutover, flip, verify, rollback),
  advanced by the move pass. The agents copy the ZFS dataset between
  themselves; `flip` (`outbound/pg/moves.rs`) points `host_id` at the new host
  and applies `Event::Moved` in one transaction. While a cutover or rollback
  holds a computer, reconcile skips it and its fleet effects wait; an open
  move counts the computer on both hosts in the held-capacity CTEs.
- `src/domain/image_upgrade.rs` + `src/domain/operator/image_upgrade.rs`: an
  operator's image upgrade of named computers (stage on their hosts, then a
  fresh system disk per idle computer, a batch at a time; rollback and pause
  when macrod does not come back), advanced by the upgrade pass (dev only,
  `agent_harness_service`). One unfinished upgrade at a time, leased by one
  replica; computers under way are held like a move's. Recorded by the
  `image-upgrade` binary (`src/bin/image_upgrade.rs`, feature
  `image-upgrade-cli`), run by hand; the Firecracker image rollout workflow
  sets desired images through `teammates_admin images` instead.
- Goldens: staging an upgrade also stages on every admitting Firecracker
  host (`operator/hosts.rs` `admitting_firecracker_hosts`) and has each
  build the image's golden for every shape in
  `image_upgrade::new_computer_shapes` and of its upgraded computers (`HostImages::golden`/`build_golden`;
  the Docker fleet's are always ready); a host counts staged only once
  they are ready, and a failed build fails the upgrade.
  `src/domain/operator/goldens.rs` (`ensure_goldens`, the harness's goldens
  pass) keeps the goldens of the images new computers boot
  (`image::NewComputerImages::every`) ready on those hosts, building any absent one (a failed one is logged, not
  rebuilt).

- `src/domain/runtime_update.rs` and `src/domain/operator/runtime_update.rs`:
  a single-teammate runtime update, queued by a release rollout or an
  operator (`RuntimeUpdateAdmin`, `POST /internal/runtime-updates`), and run in every
  environment by the runtime update pass. `busy` (guest result 5) and
  `incompatible` (6) end one that could not drain or was restarting or
  landing, or whose head the bundle cannot run. Every terminal outcome
  stamps `finished_at`. The Postgres lease holds the computer against
  moves and image upgrades while the host's fixed guest updater runs.
  Repeated failed settlement probes past the deadline leave a recovery
  hold that a successful image upgrade clears.
  The controller (`outbound/configured_fleet/runtime_update.rs`) reads the
  updater's stdout as it streams: each `macro-agent-runtime-phase=` line
  opens or closes a `computer.runtime_update.<phase>` span under
  `computer.runtime_update.guest`, and the drain and restart starts reach
  the operator as `RuntimeUpdateProgress`, which stamps `fenced_at` and
  `restarted_at` under the lease. `ComputerService::agent_online` stamps
  `back_online_at` and emits `computer.runtime_update.back_online`
  (`unavailable_ms`, `offline_ms`); see the
  [rollout runbook](../../docs/runbooks/firecracker-computers-rollout.md).
- `src/domain/runtime_release.rs`, port `ports/runtime_releases.rs`
  (`RuntimeReleaseCatalog`: `list_versions`, `get`, `newest_in_major` by SemVer,
  prereleases excluded) and
  `outbound/runtime_release_catalog.rs` (S3): the read side of the teammate
  runtime release catalog, `agent-runtime-bundles/releases/<version>.json`,
  which the Teammate runtime release workflow writes. Malformed records are
  skipped with a warning. The same adapter is the `BundleUrls` port,
  presigning bundle downloads; agent_harness_service builds it from
  `TEAMMATE_RUNTIME_BUCKET` and the process's AWS config. A bundle is
  `well_formed` to be stored and `valid` against a `BundleOrigin` to run:
  the operator checks it against its deployment's `runtime_bucket_url`
  (`TeammateRuntimeBucketUrl`: the S3 bucket's virtual-hosted origin in dev
  and prod, LocalStack path-style locally), the same origin the computer's
  enrollment names and its updater accepts.
- `src/domain/release_channel.rs`, port `ports/release_channels.rs`
  (`ReleaseChannels`), adapter `outbound/pg/release_channels.rs`
  (`PgReleaseChannels`), fake `domain/fakes/release_channels.rs`: teammate
  runtime release channels, rows in each environment's `release_channel`
  (none seeded; with none, nothing rolls), each computer's
  `hosted_runtime.runtime_channel` (NULL: the default channel) and
  `runtime_version` (NULL: the image's runtime, or a bundle that is no
  release), written only with the outcome of the update that applied it
  (`finish_runtime_update`, same transaction, computer row first; a
  `rollback_failed` clears it), cleared when the computer's image changes
  (`record_image`), and cleared when a lease takes over an update an
  earlier lease may have run on the guest (`forget_runtime_version`): the
  planner takes it, not an attempt's outcome, as what the computer runs. A channel's major is
  fixed; its candidate becomes its target only through `promote_candidate`;
  storage never checks a version against the release catalog, so callers
  of `set_candidate` and `promote_candidate` do; a rollout pass's writes
  (`promote_candidate`, `halt`) go through only while the
  channel is unpaused and as the pass read it (same target, candidate and
  `updated_at`), so a pass that read it before an operator paused it or
  set a rollback candidate never undoes that;
  `mark_pause_notified` names the pause it paged about (`paused_at`);
  `BatchPlan::batch_sizes` splits computers by cumulative percent. Written
  by an operator through `src/domain/channel_admin.rs` (`ChannelAdmin`:
  versions checked against the catalog, `update_settings` only from the
  settings read, `set_target` drops the candidate; `unpause` stamps
  `resumed_at`). See the
  [rollout runbook](../../docs/runbooks/firecracker-computers-rollout.md).

- `src/domain/runtime_admin.rs` (`RuntimeAdmin`, `RuntimeCommand`): the
  teammates control plane's `runtime` area (`crates/teammates_control`,
  `POST /internal/admin`). The desired runtime is the default channel's
  target: `SetDesired` (a version, or `Newest` of the channel's major) sets
  it only while it is still the `expected` one the operator read
  (`ReleaseChannels::set_target` guards on it), creates the `default`
  channel on first use, and keeps that channel all at once (batches
  `[100]`, no pause on rollback). `Update` and `Status` are one computer's
  update, its `confirm` the typed computer id.

- `src/domain/image_admin.rs` (`ImageAdmin`, `ImagesCommand`, port
  `ImageCatalog`, adapter `outbound/pg/image_catalog.rs`): the control
  plane's `images` area. `Publish` records an `image_release` (version,
  source commit, files; the same files again is a no-op, other files or
  files an earlier upgrade of the version rolled out differ: refused);
  `SetDesired` sets one family's (`regular`, `agent`: `agent_user_id` on
  the computer) `desired_image` only while it is the `expected` one read,
  and only to a staged release (an upgrade of it got past staging).
  Files live at `image_file_key` in `TEAMMATE_RUNTIME_BUCKET`, presigned
  by `S3RuntimeReleaseCatalog` (`ImageFileUrls`). New Firecracker
  computers boot their family's desired image (`DesiredImages`, the
  operator's `image::NewComputerImages`; a family without one fails the
  create effect with `NewImageError::NotSet`); the local Docker fleet
  boots the configured `COMPUTERS_IMAGE`/`COMPUTERS_AGENT_IMAGE` tags.
  `Fleet::create` boots the image it is given.
  `src/domain/operator/image_convergence.rs` (`ImageConvergence::pass`,
  span `computer.image_convergence.pass`): while no upgrade is open, starts
  one image upgrade: with no computers to stage the newest release no
  upgrade staged (a failed staging is retried after `RETRY_DELAY`), else
  of up to 50 due computers of the first family off its desired image
  (running, awake, on a Firecracker host, not failed toward it within
  `RETRY_DELAY`); runs where the upgrade pass runs.

- `src/domain/release_rollout.rs` (`plan_rollout`, pure) and
  `src/domain/operator/release_rollout.rs` (`ReleaseRollout::pass`, wired in
  `services/agent_harness_service/src/computers.rs`): the release rollout.
  Each pass, per unpaused channel, holds the channel's rollout lock
  (`ReleaseChannels::lock_rollout`: a transaction-scoped Postgres advisory
  lock on `release-rollout:<channel>`; a replica that can't take it skips
  the channel), so passes on different replicas never interleave, and the
  update pass's claim tries the same key and skips the channel's updates
  while a pass holds it: the claim (one short transaction: the row and the
  lock, then a fresh read of whether the rollout still covers it, then the
  lease) is where an update is authorized, and from it the update counts as
  in flight. Before the lock (S3 never runs under it): check the release is
  in the catalog, skip the reads when `ReleaseChannels::rollout_pending`
  finds nothing to do (no candidate only), presign the bundle URL. Under the lock, read
  the channel again (changed since: skip this pass), read the channel's computers
  (`channel_computers`: `ready`, `held`) and this rollout's updates
  (`RuntimeUpdates::rollout_attempts`: `agent_runtime_update` rows tagged
  `channel`, `release_version`, `batch`), then pause, start (`request_rollout_updates`: one transaction under the
  channel row's NO KEY UPDATE lock, only while the row's `updated_at` is
  still the pass's `RolloutScope::revision`, counts read once, only computers still
  on the channel start or fill a batch, a start only from the computer's
  newest attempt the plan saw (`RolloutStart::after`), `MAX_IN_FLIGHT` unsettled per
  channel) or promote. A pass is given the hosts its replica drives
  (`ComputerOperator::driven_hosts`, the hosts whose updates its update
  pass claims): a computer elsewhere is never ready nor started, whether or
  not its host has an endpoint (the local Docker home host has none).
  Sleeping computers are deferred (block nothing); the
  update pass marks its own "not running at the claim" refusals
  (`defer_runtime_update`, `deferred_at`) and the queued updates of a
  channel that paused or rolls another release since, or of a computer no
  longer on it (`RuntimeUpdate::halted` at the claim: one no lease tried is
  deferred at once, even near its deadline), and every other refusal is a
  try. An `applied` outcome passes its computer: it is the updater's own
  readiness receipt; the online report only times downtime. `follow_newest`
  and `max_unavailable` are stored but not acted on yet. Three refusals in a row skip a computer
  (`exclusion`, logged once by the update pass). A newly held computer
  pauses the channel; one held since before the last unpause is skipped.
  No state outside channel and update rows. A pause pages once:
  `mark_pause_notified` first, and only the replica that marks logs
  (`rollout.halted = true`). Halting evidence older than the channel's
  `resumed_at` is ignored. See the
  [rollout runbook](../../docs/runbooks/firecracker-computers-rollout.md).

## Scope

- Owns: computer rows, hosts, outbox, timers, lifecycle, the computer spec.
- Not here: harness rows and pairing → `crates/harnesses`; the subscription's
  seat logic → `crates/teams`; macrod enrollment → `crates/coding_agent_worker`.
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

- `cargo test -p hosted_runtimes` (`SQLX_OFFLINE` unset for DB tests).
- `cargo run -p hosted_runtimes --example firecracker_fleet_smoke -- …` drives
  create → exec → power → destroy against a Firecracker host agent.
- With `macro-box:latest` loaded, run the Docker isolation regression with
  `cargo test -p hosted_runtimes listing_cannot_expose_another_fleets_containers_to_reconciliation -- --ignored`.
- With `busybox:latest` pulled, run the Docker exec regression with
  `cargo test -p hosted_runtimes exec_streams_stdin_to_stdout_and_reports_the_exit_code -- --ignored`.

## Gotchas

- Timers are never cancelled: `transition` ignores events that no longer apply,
  so a new state must guard every timer event it can receive.
- Each computer's effects run strictly in outbox order (`lease_effects` leases
  only a computer's oldest effect per worker).
- A pool timeout is `ports::StorageUnavailable`
  (`ComputerError::is_storage_unavailable`): passes skip the tick and effects
  keep their attempts. Never count it as an effect failure.
- Rollout from billed computers: replicas of the billed code read rows this
  code writes, so `outbound/pg/rollout.rs` writes every computer as comped
  (`comp_reason = 'free'`, a `billing` and `billing_changed_at` in the state
  JSON) and `due_timers` skips the timer kinds only billed code schedules.
  New code ignores those fields. Remove the shim with the follow-up drop
  migration once no billed replica runs.
- `PageOperator` is the log event `computer needs an operator` (error level);
  alerts key on it.
- `NotifySetup` tells the buyer how first setup ended through the
  `ports::SetupNotices` port (adapter: team_agents
  `outbound/setup_notices.rs`): `Ready` on the first macrod connection,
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

- Docs: [Macro computers](../../docs/architecture/macro-computers.md) ·
  [setup trace runbook](../../docs/runbooks/computer-setup-traces.md) ·
  [overcommit runbook](../../docs/runbooks/computer-overcommit.md) ·
  Skill: `cloud-storage-hexagonal-architecture`
