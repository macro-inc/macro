# hosted_runtimes

## What it is

Macro computers: hosted VMs a team buys, each running macrod so it shows up
in Settings → Runtimes like a paired machine. This crate owns the computer
lifecycle, capacity, purchase/billing orchestration and the fleet ports.

## How it works

`domain::lifecycle::transition(state, event, context)` is pure; `ComputerRepo::apply`
locks the row, runs it and stores state, outbox effects and timers in one
transaction. Workers run the effects: billing in authentication_service, fleet
effects and timers in agent_harness_service. The full system (rollout,
configuration, billing, capacity, enrollment, setup tracing) is in
[docs/architecture/macro-computers.md](../../docs/architecture/macro-computers.md);
read it before changing behaviour.

## Start here

- `src/domain/lifecycle.rs` + `lifecycle/test.rs`: states, events, effects, invariants; `lifecycle/billing.rs` holds the billing and charging transitions.
- `src/domain/service.rs`: the team-facing `ComputerService` (purchase, offers, purchase_offers, list, power, retry, cancel, release). `purchase_offers` is the buy dialog's listing: one `Billing::purchase_terms` call for every size (today's prorated charge, renewal date, card), never made on the purchase path.
- `src/domain/enrollment.rs`: the first-boot contract with `macrod enroll`.
- `src/domain/image.rs`: versioned images and the root/data disk split.
- `src/domain/size.rs`: `SIZE_SPECS`, every tier's vCPUs, memory, root and
  `/home` disks and units written out; tests pin them to the fleet's derivations.
- `src/domain/operator.rs`: the control plane (fleet effects, timers, reconcile,
  macrod presence); wired in `services/agent_harness_service/src/computers.rs`.
- `src/inbound/axum_router.rs`: `/team/computers*`, mounted by
  authentication_service.
- `src/outbound/pg/agents.rs`: `ComputerAgents`, also alone as
  `PgComputerAgents`, which implements harnesses' `ComputerTeamAgents` so
  harness listings mark an agent teammate's computer.
- `src/outbound/`: Postgres repo, `FirecrackerFleet` (the Firecracker host
  agent, `crates/firecracker_host_api`), dev-only `DockerFleet`,
  `ConfiguredFleet` (one host's fleet) and `HostFleets` (the `ports::Fleets`
  the operator drives: a `FirecrackerFleet` per host row with an endpoint,
  or the local Docker home host).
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
  The same pass keeps each awake guest's minute (running a process, not
  hibernated, read or not) in `hosted_runtime_awake_hour` (`record_awake`: a
  bit per minute, idempotent, never pruned), which teammate billing sums.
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
  when macrod does not come back), advanced by the upgrade pass (every
  environment, `agent_harness_service`). One unfinished upgrade at a time, leased by one
  replica; computers under way are held like a move's. Recorded by the
  `image-upgrade` binary (`src/bin/image_upgrade.rs`, feature
  `image-upgrade-cli`), which the Firecracker image rollout workflow runs.

- `src/domain/runtime_update.rs` and `src/domain/operator/runtime_update.rs`:
  a single-teammate runtime update, queued by the dev
  `agent-runtime-update` CLI or a release rollout, and run in every
  environment by the runtime update pass. `busy` (guest result 5) and
  `incompatible` (6) end one that could not drain or was pausing, landing
  or frozen, or whose head the bundle cannot run. Every terminal outcome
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
  `TEAMMATE_RUNTIME_BUCKET` and the process's AWS config.
- `src/domain/release_channel.rs`, port `ports/release_channels.rs`
  (`ReleaseChannels`), adapter `outbound/pg/release_channels.rs`
  (`PgReleaseChannels`), fake `domain/fakes/release_channels.rs`: teammate
  runtime release channels, each also naming a guest image release
  (`image_target`, `image_candidate`; `set_image_candidate`,
  `promote_image_candidate`), rows in each environment's `release_channel`
  (none seeded; with none, nothing rolls), each computer's
  `hosted_runtime.runtime_channel` (NULL: the default channel) and
  `runtime_version` (NULL: the image's runtime). A channel's major is
  fixed; its candidate becomes its target only through `promote_candidate`;
  storage never checks a version against the release catalog, so callers
  of `set_candidate` and `promote_candidate` do;
  `mark_pause_notified` names the pause it paged about (`paused_at`);
  `BatchPlan::batch_sizes` splits computers by cumulative percent. Written
  by the `release-channel` binary (`src/bin/release_channel.rs`, feature
  `release-channel-cli`; writes need `--yes`; `unpause` stamps
  `resumed_at`). See the
  [rollout runbook](../../docs/runbooks/firecracker-computers-rollout.md).

- `src/domain/image_release.rs`, port `ports/image_releases.rs`
  (`ImageReleaseCatalog`), adapter `outbound/runtime_release_catalog.rs`
  (the same S3 catalog struct): the guest image release catalog,
  `firecracker-images/releases/<version>.json` (files, source commit,
  derivation, baked teammate runtime version), which the Firecracker image
  release workflow writes; `image_sources` presigns each file for a host.
  `ImageVersion::release` names a release's image, `macro-box/<x.y.z>`.
- `src/domain/operator/channel_images.rs`
  (`ComputerOperator::stage_channel_images`, wired in
  `services/agent_harness_service/src/computers.rs`): the channel image
  pass. Unpaused following channels take the newest image baking their
  runtime major as image candidate; every channel's image target and
  candidate are staged on each admitting Firecracker host this control
  plane drives (no other image is staged); a candidate every such host
  holds becomes the image target, and none is promoted with no such host.
  A host added later (`hosted_runtime_host.images_staged_at` NULL) takes no
  purchase (`reserve`, `allocation`) until the pass has staged all of them
  on it and marked it (`mark_host_images_staged`); past
  `HOST_IMAGE_DEADLINE` each pass logs an error. A new computer is created
  from its channel's image target (`ComputerRepo::channel_image`: the pinned
  channel, else the default; `image::ChannelImage`), read at each Create
  effect; `FirecrackerFleet::create` refuses for good without one, and the
  Docker fleet ignores it for its local builds (`docker_fleet::DOCKER_IMAGES`).
  `operator::channel_images::check_default_channel_image` is the harness's
  startup check (it logs; it never stops startup), and
  `operator::channel_images::set_image_target` the audited `release-channel
  set-image` write for bootstrap and break-glass. Nothing moves an existing
  computer to its channel's image yet.
- `src/domain/release_rollout.rs` (`plan_rollout`, pure) and
  `src/domain/operator/release_rollout.rs` (`ReleaseRollout::pass`, wired in
  `services/agent_harness_service/src/computers.rs`): the release rollout.
  Each pass, per unpaused channel: follow the newest release (settling a
  replaced candidate first), check the release is in the catalog, skip the
  reads when `ReleaseChannels::rollout_pending` finds nothing to do (no
  candidate only), read the channel's computers
  (`channel_computers`: `ready`, `held`) and this rollout's updates
  (`RuntimeUpdates::rollout_attempts`: `agent_runtime_update` rows tagged
  `channel`, `release_version`, `batch`), record applied versions, then
  pause, start (`request_rollout_updates`: one transaction under the
  channel row's NO KEY UPDATE lock, counts read once, only computers still
  on the channel start or fill a batch, `MAX_IN_FLIGHT` unsettled per
  channel) or promote. Sleeping computers are deferred (block nothing); the
  update pass marks its own "not running at the claim" refusals
  (`defer_runtime_update`, `deferred_at`), and every other refusal is a
  try. Three refusals in a row skip a computer
  (`exclusion`, logged once by the update pass). A newly held computer
  pauses the channel; one held since before the last unpause is skipped.
  No state outside channel and update rows. A pause pages once:
  `mark_pause_notified` first, and only the replica that marks logs
  (`rollout.halted = true`). Halting evidence older than the channel's
  `resumed_at` is ignored. See the
  [rollout runbook](../../docs/runbooks/firecracker-computers-rollout.md).

## Scope

- Owns: computer rows, hosts, outbox, timers, lifecycle, size catalog.
- Not here: harness rows and pairing → `crates/harnesses`; the subscription's
  seat logic → `crates/teams`; macrod enrollment → `crates/coding_agent_worker`.
- Sizes are this crate's own; do not reuse `agent_harness`'s `SandboxSize`.

## Boundaries

- Depends on: `firecracker_host_api`, `pinned_tls` (fleets),
  `aws-sdk-s3` via `macro_aws_config` (the release catalog),
  `feature_flags` (rollout),
  `entity_access`, `macro_authorization`; with `outbound`, `harnesses` (its
  repository for Claude logins, never its tables).
- Used by: authentication_service (routes, billing worker), agent_harness_service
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
- A billing removal keeps one idempotency key across retries; see
  `removal_key` and the subscription guard in `crates/teams/AGENTS.md`.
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
  connection); billing passes `HostScope::Every`. Purchases land only on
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
  leaves the computer for a team retry
  (no new charge), the second (`MAX_FIRST_START_FAILURES`) releases it
  (`EndsAt{now}`, Destroy), queues `Effect::RefundPurchase` (billing worker:
  a credit note on the purchase's invoice under `computer-refund:{id}`,
  recorded as `ComputerState::refund`, then the item removed without
  proration) and `Effect::UndoAgentInvite` (agents worker), and notifies
  `SetupOutcome::Released`.
- The agents worker (`ComputerService::run_agent_effects`, run by
  authentication_service with team_agents as `ports::AgentInvites`, only with
  `COMPUTERS_AGENT_EFFECTS=true`) retries
  with `BILLING_BACKOFF` and gives up after `MAX_AGENT_ATTEMPTS` with the error
  log `agent invite undo abandoned`; a refund that exhausts its attempts logs
  `computer purchase refund abandoned`, and one that finds no paid purchase for
  a billed computer logs `computer purchase refund found no paid purchase`.
  Alerts key on all three
  (`infra/stacks/monitoring/monitors/computers.ts`).
- A charged purchase converts before it charges: the request holds the
  computer's billing guard and runs the charge while the fleet creates the
  guest (`Billing::Charging`, `Charger::Request`). Anything that acts on
  billing while charging must handle `Charging`: billing requests are
  `Rejected::PaymentPending`, releases queue `Effect::SettleCharge`, and
  `TimerKind::ChargeUnsettled` (`CHARGE_TAKEOVER`) hands a charge the request
  never answered to the billing worker (`Effect::Charge`, never abandoned).
  A billing effect turned away by `BillingError::ChangeInFlight` (another
  change to the subscription still settling, e.g. a release's item removal)
  is deferred `CHANGE_IN_FLIGHT_RETRY` (`ComputerRepo::defer_effect`), not
  backed off, and spends no attempt.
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
  30 minutes, `services/firecracker_host`). Neither reads the other's.
- Keep `#![deny(missing_docs)]` and document every public item tersely (CS-54).

## Related

- Docs: [Macro computers](../../docs/architecture/macro-computers.md) ·
  [setup trace runbook](../../docs/runbooks/computer-setup-traces.md) ·
  [overcommit runbook](../../docs/runbooks/computer-overcommit.md) ·
  Skill: `cloud-storage-hexagonal-architecture`
