# Macro computers

How Macro computers work: hosted VMs a team gets, each running macrod so it
shows up in Settings → Runtimes like a paired machine. Computers are free for
enterprise teams and teams with an active paid subscription. A computer stays
until the team releases it or removes the agent teammate it was bought for. The code lives in
`crates/ai/teammates/hosted_runtimes` (see its `AGENTS.md` for navigation), with the control
plane wired in `services/agent_harness_service/src/computers.rs` and the routes
mounted by authentication_service.
Their isolation and threat model is in
[Firecracker computers: security and isolation](firecracker-computers-security.md).

## How it works

- `domain::lifecycle::transition(state, event, context) -> Result<(state, effects), Rejected>`
  is pure. `ComputerRepo::apply` locks the row (and host), runs it, and stores
  the state, outbox effects and timers in one transaction; a `Rejected`
  request writes nothing and comes back as `Applied::Rejected`, which the
  service maps to `ComputerError::Rejected` (409). The service never re-checks
  phases.
- The state's machine is `Phase` (the guest: Provisioning, Booting, Running,
  Crashed{restarts, retry}, Stopping, Stopped, Destroying), in
  `hosted_runtime.state` (`state.phase.phase`). The host is a column and a
  `Computer` field, not part of the phase.
  `Crashed` with no `retry` gave up (too many crashes, a failed effect, a lost
  host): it paged, and `OperatorRetry` (the control plane's
  `computers retry`) restarts it; one that gave up only because its agent
  never reported online, with macrod still connected, is `Running` again at once,
  with the agent handed over anew on that connection. A give-up stops
  nothing, so a sign of life ends one whose cause can pass (`Failure::ended_by`):
  its daemon connecting ends `Power` and `KeptCrashing`, the agent reporting
  online ends those and `AgentNotStarted`; the computer is `Running` again
  with its failure cleared. `Create`, `SetupExhausted`
  and `HostLost` wait for a retry. A give-up leaves
  `daemon_connected` as observed.
- The team sees `ComputerStatusKind::Unhealthy` for a computer past its
  first connection that is `Running` with its daemon missing at one or more
  `DAEMON_GRACE` checks (`daemon_misses >= 1`, so a reconnect flap stays
  Ready; never while hibernated), `Crashed` with a restart scheduled, or
  `Booting` again after a crash inside `CRASH_WINDOW` or with a missed check
  (a retry boot, or a power-on or move with no recent crash, reads
  Starting). Before the first
  connection the same states read as setting up; only a give-up reads Failed.
- Effects run in workers keyed by outbox id: `Agents` effects (taking back an
  agent teammate) in authentication_service, `Fleet` effects and timers in
  agent_harness_service.
  A failed fleet effect retries with backoff up to `MAX_EFFECT_ATTEMPTS`, except
  a `FleetError::is_permanent` one (the host refused the request as invalid), which
  fails the computer at once (`EffectFailed`, shown to the team as Failed).
  A give-up stores a `lifecycle::Failure` kind; `ComputerStatus.failure` is
  that kind (the web marks the setup stage it names) and `failureReason` its
  fixed user-safe sentence, and the raw error stays in the logs and the
  operator page. `setup.stepStartedAt` is when the current setup step began
  (null for Booting, which records no start).
- There is one computer: every purchase buys `domain::spec::COMPUTER_SPEC`,
  which writes out every quantity; the spec tests fail if its root disk,
  `/home` disk or units disagree with what the fleet derives from a recorded
  purchase:

  | Catalog entry | vCPUs | Memory | Root disk | `/home` | Disk quota | Units |
  | --- | --- | --- | --- | --- | --- | --- |
  | `standard@2026-11` | 4 | 8 GiB | 32 GiB | 68 GiB | 100 GiB | 1 |

  Computers bought when there were sizes keep what their row saved
  (`large@2026-11`: 8 vCPU, 16 GiB, 200 GiB, 2 units; `xl@2026-11`: 16 vCPU,
  32 GiB, 400 GiB, 4 units) until released; a `/home` disk can't shrink.
  Hosts prepare the `/home` size of every computer still holding capacity as
  well as the new one's (`image::sold_home_disk_gib` over
  `OvercommitRepo::held_disk_gib`). Computers are free, so nothing is priced.
  `ComputerOffer.memoryGb`/`diskGb` carry GiB despite their wire names.
- Capacity is in units: `max(ceil(memory_gib / 8), ceil(vcpus / 4))`. Purchase
  reserves sold units on a host; starting checks awake units (`Context::host_has_room`).
- A powered-on computer stays Running until the team turns it off (Stopped).
  Fleets never pause guests; a paused Docker container is an unknown state.

## Rollout

`domain::rollout::ComputerRollout` reads `enable-macro-computers` for the
authenticated Macro user through `feature_flags`. Missing providers, missing
flags and load errors refuse team purchase and offers with 403.
Composition roots inject it with `with_rollout`; `offer_for` takes the caller
user id. Existing reads and management and workers remain
available when rollout is off. The web hides the computer UI with rollout off
while existing computers keep running: the flag is a purchase kill switch,
not a way to manage computers.

Dev only, `COMPUTERS_ROLLOUT_ALLOWLIST` (comma-separated Macro user ids, read by
authentication_service and agent_harness_service) admits those users without the
flag, so a deployment can be tested before its PostHog targeting exists. Startup
refuses it in production. The web shows the computer UI from the backend's
answer (`GET /team/computers/rollout`, the same `ComputerRollout` check), never
from its own PostHog read, so the flag and the allowlist drive both.

## Explicit configuration

Require both images, host reserve and oversell factor for either enabled fleet;
require Docker memory for Docker, and the client certificate and key every
Firecracker host agent trusts for Firecracker (each host's endpoint and pinned
certificate are on its `hosted_runtime_host` row).
See [the required variable list](../development/running-locally.md#macro-computers).
Keep the lifecycle timings (`DAEMON_GRACE`, `RESERVATION_TTL`, leases, polling)
as named policy constants. Every backoff goes through
`lifecycle::backoff(Backoff, attempt)` on tokio-retry's `ExponentialBackoff`
(`CAPACITY_BACKOFF`, `RESTART_BACKOFF`, `AGENT_UNDO_BACKOFF`, the operator's
fleet and registration backoffs); never hand-roll doubling.
Reject invalid stored numeric capacity and retry counts rather than substituting values.
In agent_harness_service the operator's repository has its own small pool
(`OPERATOR_CONNECTIONS`, a 10 s acquire timeout), apart from the session pool.
A pool timeout reaches the domain as `ports::StorageUnavailable`
(`ComputerError::is_storage_unavailable`): a pass skips its tick and warns once
per outage, and a fleet or agents effect is retried later without spending an
attempt, so a busy database never fails a computer or abandons an effect.

## Contracts

- **Fleet availability**: Inject `FleetAttachmentSource` explicitly into
  `ComputerService::new(repo, plan, clock, attachment)`; its `Attachment`
  generic has no default. Public `ComputerService::require_attached(&self)`
  returns `Result<(), ComputerError>` and is the gate HTTP-facing use cases
  run first; external callers call it before any repository read. Detached returns `ComputerError::FleetUnavailable`;
  attachment-source failures return `ComputerError::Internal`. `FleetAttachment`
  is `Attached` or `Detached` with no default; `FleetUnavailable` displays
  "computers are not available" and maps to HTTP 503 with `{message}`.
  Gate purchase, purchase_for_team, offer_for, set_power, retry and release_now
  before reads, plan checks or writes; preserve existing rollout denial
  first. Missing rows on a detached fleet return 503.
  Do not gate offer(), confirm_reservations,
  operator methods or `list`: every team member's
  Settings list the team's computers, so a detached fleet still
  answers 200 with its rows (empty for a team without computers). PostgreSQL reports attached iff any
  host heartbeat is newer than `now - HOST_HEARTBEAT_FRESHNESS` (five minutes).
  Registration refreshes the heartbeat; every reconcile pass calls
  `heartbeat_host(host, now)` without changing capacity or startup timers.
  Heartbeats are advisory: authentication_service and agent_harness_service
  may briefly disagree; attachment is not a lease.
- **Sold resources**: Snapshot `ComputerResources { vcpus: Vcpus, memory_gib: MemoryGib, disk_gib: DiskGib }`,
  and `CatalogEntryId` once at purchase. Use the versioned catalog only
  for new offers and purchases; never infer a catalog entry from resources. Fleet CPU/RAM/root
  limits, capacity and reconcile drift checks read recorded resources.
  Drift logs an operator error without resizing.
  Docker enforces/checks CPU and RAM only (overlayfs has no disk quota).
  The disk quota splits into a fixed `image::ROOT_DISK_GIB` (32 GiB) root disk
  and a data disk of the rest (`image::data_disk_gib`; see the table above);
  drift checks compare the root disk only.
  `ComputerStatus` exposes `vcpus`, `memoryGib`, `diskGib`, `catalogEntry`.
  Read the offer through `ComputerService::offer()`.
  The schema is one migration (`*_macro_computers.sql`, plus the concurrent
  harness index). The `price_id`, `comp_reason` and `extra_items` columns
  are left from billed computers: rows are written comped
  (`outbound/pg/rollout.rs`) until the follow-up migration drops them.
  `created_by` keeps the purchaser's id without a foreign key, so deleting the
  account is never blocked; harness deletion clears its reference.
- **Control-plane redeploys**: A missing macrod never reboots a fleet-observed
  Running guest. Persist consecutive misses; after three grace periods, page
  the operator and restart only macrod once per outage. Reconnection resets the
  counter; an obsolete daemon-restart effect is ignored. Stopped or missing
  awake guests retain crash/reprovision recovery. Crash-recovery effects use
  idempotent start, so replay after a lost completion cannot reboot a guest.
  Booting and disconnected Running guests use persisted `MacrodMissing` timer
  rows, never process uptime. On each successful operator registration, one SQL
  update gives that host's pending macrod timers a fresh three-minute grace;
  stale timer snapshots cannot consume the refreshed rows.
- **Effect shutdown and leases**: Keep `FOR UPDATE SKIP LOCKED` and ten-minute
  leases. Bound composite fleet calls to seven minutes and the entire leased
  batch (including lease acquisition, queueing and completion writes) to eight
  minutes; there is no lease heartbeat. Host agent request timeouts alone
  do not bound a composite effect. On cancellation, stop leasing, drain the
  current effect for up to thirty seconds, drop its future, then return only
  this batch's unfinished leases with their original deadline to `run_after =
  now`. Preserve recorded retry backoffs and replacement replicas' leases.
  Persist fleet completion, its lifecycle event, effects and timers atomically;
  preserve a macrod connection observed before creation completion.
  SIGKILL cannot release leases; replacements recover them at lease expiry.
  RPC cancellation does not cancel a host agent operation already accepted by
  the host (or a Docker daemon operation). Fleet create/start idempotence and
  idempotent crash recovery remain required; leases bound worker execution,
  not exactly-once execution of remote commands.
- **Fleet ownership**: Require explicit `COMPUTERS_CONTROL_PLANE_ID` whenever
  `COMPUTERS_FLEET` is `firecracker` or `docker`, shared across replicas but distinct per control plane.
  Stamp the Firecracker computer's `controlPlaneId` / Docker `macro.control_plane` at create;
  `Fleet::instances` lists only that owner's instances. Reconcile independently
  checks ownership and deletes orphans only after ten minutes. Creation timestamps
  are stamped once as `user.macro.created_at` / `macro.created_at`; missing or
  invalid timestamps prohibit orphan deletion. Never adopt unlabelled instances.
- **Capacity**: free sold units are sold capacity minus the units of live
  computers (phase not `destroying`) and every reservation, reserved under
  the host lock. A computer is only reserved on a host whose awake capacity
  fits it, so a sold computer can always be powered on somewhere.
  `GET /team/computers/offer` (every team member), computed from
  `ComputerRepo::allocation`, gives the one computer's `vcpus`, `memoryGb`
  and `diskGb` and reports `soldOut` while no host can sell one; a purchase
  no host can fit returns `ComputerError::SoldOut` (409, "No capacity for a
  computer right now"). Offers and purchases use the same paid-plan check.
  `allocation` reads the same holdings per host; see
  Observability for its gauges.
- **Overcommit** (`domain/overcommit.rs`, pure): each host row holds its
  settings (`cpu_allocation_percent`, `ram_allocation_percent`,
  `reserved_vcpus`, `reserved_memory_gib`, `oversell_factor`, the
  low/high/hard-ceiling memory watermarks, `start_resident_memory_mib`,
  `minimum_idle_seconds`, `memory_report_freshness_seconds`), so tuning a host
  is an `UPDATE`. Defaults were measured on an n2-standard-32 (6:1 vCPUs with
  the host agent weighting active computers' CPU, 4:1 memory, 2 vCPUs and
  16 GiB reserved, oversell 2, 70/80/90 %). Units (sales)
  are `min((vcpus - reserved) * cpu ratio / 4, (memory - reserved) * ram
  ratio / 8)`. A start or wake is admitted under the host lock only when the
  awake, unhibernated computers' vCPUs and memory fit the ratios **and** the
  host's memory report is fresh, under the high watermark and stays under the
  hard ceiling with the start, counting each start admitted since the report
  (`admitted_since_report`) at `start_resident_memory_mib`. A stale or missing
  report refuses (fail closed); the computer waits with the normal capacity
  backoff. Refusals log `host refused a start` and count
  `computer.overcommit.refusals{reason}`.
- **Relief and wakes**: the operator's overcommit pass (every 10 s, per
  host, span `computer.overcommit.host`) stores the host's report
  (`MemTotal - MemAvailable` from the host agent), hands the agent its
  limits (`memory.max` of the VMs' cgroup at the hard ceiling, and the zram
  squeeze window from the low to the high watermark), mirrors which
  guests are hibernated into `hosted_runtime.hibernated_at`, and above the
  high watermark hibernates the idlest guests until under the low one. It
  never hibernates a computer whose agent teammate has something scheduled
  within 10 minutes (`SCHEDULE_LEAD`): the teammate reports its earliest
  scheduled firing, other than the heartbeat's tick, with `PUT
  /computers/agents/me/next-wake`, kept in `hosted_runtime.next_wake_at`
  (a value more than an hour past, `SCHEDULE_STALE`, is ignored). Idle
  means under 10 % of a vCPU between passes for `minimum_idle`, and no agent
  session on the computer's harness with a turn under way or prompts queued
  (asked only under pressure). A hibernated computer stays `Running` to its
  team and counts against neither allocation nor live memory. It wakes when
  its team powers it on (`wake_requested_at`) or when a prompt finds its
  runtime absent (`computers/wake.rs` wraps the runtime connections, waits up
  to 20 s for macrod's dial, else the prompt stays queued until macrod dials).
  An agent teammate's computer also wakes for what the teammate must hear
  about: a message that mentions it, a direct message to it, or a reply in a
  thread it posted in, plus answered credential/approval cards and resolved
  vault access requests (the harness's `agent-teammate-wake` consumer of
  `macro.messages`, `macro.passwords`, and `macro.agent_approvals`,
  `computers/agent_wake/messages.rs`); mail; and its own
  schedules, which the pass wakes within `SCHEDULE_LEAD` of `next_wake_at`.
  The teammate catches up on what it missed once its streams reopen, and a
  one-off reminder that came due while it slept fires late instead of being
  dropped.
  These sources are moving, one per change, to one per-agent event log
  (`crates/ai/teammates/teammate_events`; mail is on it): a producer emits a
  `TeammateEvent` in the transaction that changes its own state, and a kind
  that wakes asks for the wake in that same transaction (`hosted_runtimes`'
  `AgentWakeRequests`). Mail emits `mail.received` where `agent_mailbox`
  records it, and the teammate catches its mailbox up for each one. DMs and
  mentions still wake through the consumer above. The harness also exposes
  `POST /internal/computers/agents/{user_id}/wake` for explicit wakes with the
  internal key. The computer pulls the log by cursor with `GET
  /computers/agents/me/events?after=<seq>&wait=<s>` (a long poll answered on
  the log's commit `LISTEN`) and acks it with `POST
  /computers/agents/me/events/ack`. A wake request keeps its first asker's
  cause and traceparent (`wake_requested_cause`, `_traceparent`), and the
  pass's `computer.overcommit.wake` span records the cause and joins that
  trace.
  Wakes are admitted like starts and run through a per-host queue
  `max_concurrent_starts` wide; refused ones stay requested and the pass
  retries them, longest waiting first. The host agent does the rest on its
  own, inferring activity from each VM's CPU use: `cpu.weight` by activity
  (what makes the 6:1 vCPU default safe) and the zram squeeze of idle guests
  between the low and high watermarks, before relief hibernates anyone.
  Each setting, its default and how to change it on a live host:
  [computer overcommit runbook](../runbooks/computer-overcommit.md).
- **Purchase**: `ComputerService::purchase(PurchaseRequest { purchase_key, team_id, created_by, name })`
  → `Purchase::{Ready(id), Confirming(id)}`. It checks the team's plan first
  through `ports::PaidPlan::require_paid_plan`. Enterprise teams pass without
  a Stripe subscription. Other teams need an active Stripe subscription.
  A trial returns 403 with `code: "team_on_trial"`, and a missing or inactive
  subscription returns 422. The client's `purchase_key` (one per Buy dialog,
  reused on retry) makes
  `ComputerRepo::reserve` return what the key already led to
  (`Reserved::{New, Pending, Purchased}`), so a retry never buys a second
  computer; a key used by another team is `PurchaseKeyConflict`. A
  `computer_reservation` row (id = the future computer id) holds the units;
  the request converts it at once (`convert_reservation`: delete it, insert
  the computer in Provisioning and enqueue Create in one transaction; the
  fleet operator wakes on LISTEN) and answers `Ready` (200). A reservation
  the request didn't convert (it died part way) is `Confirming` (202) to a
  retry and is converted by `confirm_reservations` (authentication_service's
  reservation confirm worker) after `CONFIRM_DELAY`. Status/list show a
  reservation as status `purchasing`; every request on a reservation is
  `ComputerError::NotPurchased` (409).
- **Release**: a computer leaves only when the team releases it
  (`POST /team/computers/{id}/release`, with its name; Destroy +
  RevokeHarness at once), when the agent teammate it was bought for is
  removed, or when the team is deleted. Nothing expires or lapses.
  Computers bought while they were billed keep their Stripe items until an
  operator removes them:
  [Stripe items of computers bought before they were free](../runbooks/computer-stripe-items.md).
- **Team deletion**: `TeamComputerRelease::release_team` deletes the team's
  reservations first (one converting meanwhile is then listed as a computer;
  a deleted one never converts) and releases every live computer through the
  normal effects;
  teams calls it before cancelling the subscription. `hosted_runtime.team_id`
  has no foreign key, so rows outlive the team until their effects ran.
- **Waiting for capacity**: Preserve stopped fleet state and project
  `power_on_requested` with power On as `ComputerStatusKind::WaitingForCapacity`
  (also provisioning with `start: false`). Suppress setup progress while waiting.
  Persist the wait as `capacity_wait: Retry { attempt, next_at }` on the
  first blocked start: check room after `CAPACITY_BACKOFF` (20, 40, 80, 160,
  320, then 600 seconds, capped). A repeated power-on or a
  stale timer does not bypass the deadline. Log each new deadline once.
  When a computer leaves awake, enqueue immediate `CapacityChanged` timers for
  waiters on its host in the same transaction. Lock the host before computer
  and timer rows, including timer delivery, to serialize start reservations and
  avoid lock inversion. Power-off, a successful start and release clear the wait.
  Runtimes shows "Waiting for space on the host" with a hint to turn
  off or release another computer. Waiting computers remain power-manageable.
- A bought computer's harness starts with "Don't ask before acting" on: the
  harnesses service creates every hosted harness with `allow_permission_bypass`.
- **Default agent**: the first macrod connection (`enrolled_at` unset) calls
  `Harnesses::create_default_agent`, which gives the team a coding agent on the
  computer's harness unless one is already bound (`DefaultAgent::{Created { agent_id }, AlreadyBound}`).
  A created agent's bot id is stored as `hosted_runtime.default_agent_id` and
  exposed as `ComputerStatus.defaultAgentId` (it can name a since-deleted agent).
  It never runs again, so a deleted or rebound agent stays gone; a failure is
  recorded on the `computer.default_agent` span and enrollment carries on.
  A computer bought for an agent teammate (`ComputerAgents::agent_of`) gets no
  coding agent: it is the teammate's.
- **Agents go with the computer**: `Harnesses::revoke(&Computer)` (the
  `RevokeHarness` effect of release) deletes the harness,
  then every agent bound to it, inside the one effect. The harness delete locks
  its row `FOR UPDATE` and agent binds hold it `FOR SHARE`, so a concurrent
  bind is either deleted too or refused. `ComputerStatus.agentCount` counts the
  live agents on the computer's live harness, teammates' private ones included
  (`ComputerRepo::agent_counts`), for the release warning.
- **Guided setup**: `POST /team/computers/{computer_id}/setup-complete` →
  `ComputerStatus`, `ComputerService::complete_setup`, records
  `setupCompletedAt` once (idempotent). Allowed to the team's owner and admins
  (`AdminTeamRole`), as Claude sign-in is (owner access to the computer's
  harness, the web's `canManageClaude`); others get 403.
- **Status**: `ComputerService::list(team_id)` →
  `ComputerStatus` with `setup: Option<SetupProgress>` (Creating → Booting
  → Connecting → Ready, positions 1–4) until macrod first connects. A
  reservation not yet converted reports status `purchasing`, step
  `creating`. Readable by any team member.
- **Retry/reprovision**: `ComputerService::retry(team_id, computer_id)` → `ComputerStatus`,
  exposed to team admins at `POST /team/computers/{computer_id}/retry`. Only
  computers that gave up (`Crashed` with no retry) can be retried; the
  lifecycle rejects others with `Rejected::NotFailed` (409).
  Applies `TeamRetry` (like `OperatorRetry`, but it sets
  `ComputerState::retried_by_team`, so a give-up before the computer next
  boots logs instead of paging; a boot clears it) and never touches
  purchases. A typed missing
  fleet instance completes its effect and applies `InstanceLost`: recreate on the
  same host, computer row and harness id, starting only with power On and room.
  Reconcile also detects missing gave-up/Stopped guests; awake guests
  first follow crash/restart. Re-enrollment re-keys the harness. Missing
  stop/destroy are idempotent successes.
- **Reprovision**: `InstanceLost` recreates the guest from the fleet's
  configured image for it (the agent image for an agent computer) for the same harness, on the data
  disk the lost guest left (homes, Claude login and Docker data survive).
  The new enrollment generation makes the guest claim again: on a person's
  computer `macrod enroll` claims a fresh pairing and replaces only the
  enrollment marker and credential; on an agent's the teammate guest daemon
  claims a new computer credential with the generation's guest secret.
- **Data disk**: every computer has one, created with the guest and deleted
  by `Fleet::destroy` with it. Firecracker: the host agent creates the
  computer's `/home` volume (`homeDiskGib`) beside its copy-on-write root disk
  and reuses one a lost guest left behind. The guest mounts it at `/home` and
  keeps `/var/lib/macrod` there. Docker: named
  volumes `macro-computer-<id>-home` (`/home`) and `-macrod`
  (`/var/lib/macrod`). Create and destroy are idempotent and leave no volume
  behind a destroyed computer: a retried Create reuses the volume an earlier
  attempt made.
- **Goldens**: a Firecracker host restores a new computer from the golden of
  its image and shape, built on first use (~75 s, answered `goldenNotReady`
  meanwhile). The control plane builds them ahead, through `HostImages`
  (`golden`, `build_golden`) for the shapes in
  `image_upgrade::new_computer_shapes` (the computer spec's) and, for an
  upgrade, its computers' own: an image upgrade counts a host staged only once the image's goldens are ready on
  it, and stages on every admitting Firecracker host; the goldens pass
  (`operator::goldens`, every 60 s) keeps the goldens of the images new computers boot
  ready on every admitting Firecracker host. The goldens prune (same module,
  every 10 minutes) deletes through `HostImages` (`goldens`, `delete_golden`)
  the goldens `KeptImages::verdict` lets go: images no family needs that
  nothing on the host uses. Placement does not yet look at goldens.
- **Images**: images are versioned names (`macro-box/<version>` on Firecracker,
  `macro-box:<tag>` on Docker), in two families: regular computers and agent
  teammates' (`macro-box-agent/<version>`). On Firecracker, each family's
  desired image (`desired_image`, set through the control plane's `images`
  area once its release is staged) is what a new computer of the family
  boots, and the image convergence pass upgrades running ones onto it
  (`hosted_runtimes::domain::image_admin`). A local Docker fleet boots its
  configured `COMPUTERS_IMAGE` / `COMPUTERS_AGENT_IMAGE` tags. Both reach
  the operator as `image::NewComputerImages`, which picks by the computer's
  role, so a recreated agent computer stays an agent one; a family without
  a desired image fails the create rather than fall back. An existing guest
  keeps the image it records. `hosted_runtime.image` records the image each computer was created
  from (`Fleet::create` returns it, stamped as `user.macro.image` /
  `macro.image` on the guest).
- **Enrollment**: `Enrollment { computer_id, generation, claim, name, deployment, traceparent }`
  is the one-time `user.macro.enrollment` JSON or Docker file. `claim`
  (`EnrollmentClaim`, flattened and tagged by `role`) is a person's computer's
  harness pairing (`pairing_id`, `device_secret`), which macrod claims, or an
  agent's `guest_secret`, which the teammate guest daemon claims its computer
  credential with; an agent's computer gets its team harness
  (`create_hosted_harness`) but no pairing. `deployment`
  (agent harness, document storage, app and egress URLs) comes from the
  injected `DeploymentSource` for each enrollment and is never stored; neither
  secret is stored in `hosted_runtime`, outbox effects, timers, or logs (the
  guest secret only as its hash), and the fleet copy is removed by
  `clear_enrollment` once the computer connects.
  `Effect::Create { host, start, generation: EnrollmentGeneration }` carries no
  issuance material. `hosted_runtime.enrollment_generation` starts at zero and
  is reserved and advanced inside `ComputerRepo::apply`, atomically with the
  transition and Create outbox insert. First provisioning reserves 1; retries
  keep that generation even when creation or issuance fails. `InstanceLost`
  reserves its successor.
  Fleet Create checks the persisted generation and claim before
  polling `FleetEnrollment::issue`: an already-claimed guest (a person's
  recorded pairing claimed, an agent's guest claim of the generation made)
  completes without issuance or re-keying. An unclaimed guest receives a
  fresh enrollment and a restart of its enrollment: the enroll and macrod
  units on a person's computer, `teammate-guest.service` on an agent's, so it
  applies the replacement values without rebooting a running guest. A stopped guest starts
  normally. Creation runs under the per-computer enrollment guard
  (`hosted-enrollment:<computer UUID>` advisory key), also taken by the harness
  claim transaction. Claims recheck the device-secret hash after acquiring it.
  This fences claims racing a retry, including retries after an expired effect lease.
- Fleet host discovery must not abort harness startup: report unhealthy and retry
  registration after 10, 20, 40, then 60 seconds, holding fleet effects and timers
  until registration succeeds without consuming their attempts.
- **Claude sign-in notices**: `domain::claude_sign_in::due_notice(now, sign_in)`
  is pure: within three days of the expiry harnessd last reported
  `ExpiresSoon`, within one day `ExpiresToday`, once passed `Expired`. Each
  `ClaudeSignIn` is a computer's active Claude login, and its last notice
  (stage and the expiry it warned about) is stored on that login row
  (`harness_account_logins.notice_*`), so a new sign-in starts over; one for an
  older expiry no longer counts,
  nothing follows `Expired` for the same sign-in, and a later stage skips the
  ones it overtook. `ComputerOperator::notify_claude_sign_ins(sign_ins, notices)`
  sends each due notice to the signer plus the team's owner and admins, then
  records it; a failed send is not recorded, so the next pass retries it, and
  one computer's failure never stops the rest. Span:
  `computer.claude_sign_in.check` (`checked`, `notified`, `failed`); never put
  user ids or emails on it. The ports (`ClaudeSignIns`, `ClaudeSignInNotices`)
  are implemented in agent_harness_service.
- **Setup notices**: `transition` emits `Effect::NotifySetup` when first setup
  ends: `Ready` on the first macrod connection (before `setup.connected_at`
  latches), `Failed` when a not-yet-connected computer gives up, once per
  attempt. The fleet worker sends it to the buyer (`created_by`) through the
  `SetupNotices` port as a `computer_setup` notification; a send that keeps
  failing is dropped after its retries and never fails the computer. For an
  agent teammate's computer the notice carries the agent (`agent_of`) and goes
  to the agent's inviter by the agent's name, but only when it failed: macrod
  connecting doesn't start the agent, so "<name> is ready" is sent by the auth
  service when the agent first reports online (`POST /team_agents/me/online`,
  `crates/ai/teammates/team_agents/AGENTS.md`), under the same notification id.
- **Failed first start**: the first start lasts until setup completes and,
  for an agent teammate's computer, until the agent reports online
  (`awaiting_agent`; the report applies `AgentOnline`, and an
  `AgentStartDue` timer `AGENT_START_DEADLINE` (3 min) after its guest daemon
  connects fails it with `Failure::AgentNotStarted`). A lost host is no strike: a
  host outage must not release every computer setting up on it. The first
  give-up in it waits for a team retry on the same computer,
  unless the agent then reports online after all, which recovers it. The second
  (`MAX_FIRST_START_FAILURES`) releases the computer (Destroy,
  RevokeHarness), queues `UndoAgentInvite`, and notifies
  `SetupOutcome::Released` (a `computer_setup` `Failed` notice with
  `released`). The agents
  worker (authentication_service, team_agents as `AgentInvites`) takes the
  agent back: keys, repository, membership and seat; the account stays.
- **Gateway**: computers call Claude via `ANTHROPIC_BASE_URL=<agent harness service>/anthropic`
  with a per-session token; see `services/agent_harness_service/AGENTS.md`.

### Agent teammate computers

`ComputerService::purchase_for_agent` is `purchase_for_team` with the computer
linked to an agent account (`hosted_runtime.agent_user_id`, one computer per
agent); `ComputerAgents` reads the link. hosted_runtimes knows nothing else about
the agent: its enrollment names only `role: agent` (`ComputerRole`, which
picks the guest image and what the guest grants its user) and carries no
credential. It runs no macrod: its presence is the teammate guest daemon's
socket (`GuestConnected`, `GuestDisconnected`; `docs/design/teammates-control-plane.md`,
"The teammate guest daemon"). When the daemon connects while the agent hasn't
reported online, the lifecycle queues `Effect::DeliverAgent` (and the
`AgentStartDue` deadline); the operator publishes `{computer, generation}`
(plus trace context) on the runtime bus via `Harnesses::deliver_agent`, and
only the replica holding the daemon's socket issues the agent's environment
through its `AgentEnrollmentSource` (team_agents' `issue_enrollment`, which
rotates the agent's key) and sends it as `agent.deliver`, after
`runtime.install` of the desired runtime when the guest has none.
Each connection hands it over again until the agent reports online.
After that, only an operator's redelivery (`hosted_runtimes_core::agent_redelivery`,
`teammates_admin computers redeliver`) hands a running agent its environment
again, issued with team_agents' `redeliver_enrollment`, which keeps the
agent's previous key until it reports online with the new one.
team_agents reads an agent computer's roster state with
`ComputerService::status_for_roster` (answered on a detached fleet too) and
releases it with `request_release` when the agent is removed: normal release
effects, no fleet access or name confirmation, team ownership still checked.

An agent teammate is a member people reach by message, so nothing else runs on
its computer. `PgComputerAgents` (the `ComputerAgents` reads on their own)
implements harnesses' `ComputerTeamAgents`: the harness listings and a patch's
answer carry `team_agent_user_id` on the computer's harness, and
`HarnessTeamAgents::harness_team_agent` answers for one harness. Saved agents
(bots create/update/patch) and session opens (`persona_for_owner`, and a
runtime's external create) refuse such a harness with 409 "This computer
belongs to an agent teammate. Message them instead." The agent runs on
Macro's model access, so the Claude sign-in routes refuse its computer (400)
and the sign-in started ahead of setup skips it (`ComputerSetup::AgentTeammate`).
The harness stays in
`GET /harnesses`, where the agent's DM banner finds it by `computer_id`; the web app's
runtime lists read `useRunnableHarnessesQuery` /
`useRunnableHarnessDirectoryQuery`, which drop it.

## Typed boundaries

- Use shared `computer_id::ComputerId`, `pairing_id::PairingId` (re-exported by `domain::ids`), `domain::ids::HostId` and `harness_id::HarnessId`; keep team IDs as UUIDs until a shared team identity exists. Convert only at external/storage boundaries.
- Pass `MacroUserIdStr<'static>` through domain models, ports and services; parse inbound strings and stored buyers at their adapter boundaries. Keep wire fields as strings.
- Construct `ComputerName` to trim and validate display names. `DeviceSecret` redacts Debug/Display and zeroizes on drop; expose only for pairing or enrollment transport. It deliberately has no Serialize implementation.
- Keep serde newtypes transparent and validate string deserialization through `TryFrom<String>`; serde does not allow `transparent` together with its `try_from` container attribute.

## Operational notes

- Preserve undecodable rows as `ComputerRecord::NeedsAttention` with row id, team,
  host and a static field-and-rule reason; never include parser errors or stored
  values in quarantine logs. Keep their ids in expected instances and treat
  quarantine as present in orphan checks. Only validated computers receive
  lifecycle events or have fleet effects/timers selected; repair resumes
  pending work. Retain raw purchase metadata for display only.

- DockerFleet enforces recorded vCPU and memory limits through cgroups without
  CPU pinning; dev-only Docker guests still see host totals in `/proc` and
  `nproc`. Do not add lxcfs; Firecracker guests see their real CPU and memory limits.

- Lifecycle state stores the phase tag at `state.phase.phase`; SQL selectors
  must read that nested tag.
  Effect worker, timer kind, notice stage and provider are Postgres
  enums mapped with `sqlx::Type` (the adapter's
  `OutboxWorker`, `TimerKind`, `ClaudeSignInStage`, `AgentProvider`).
- A deployed control plane drives every Firecracker host: each
  `hosted_runtime_host` row with an `endpoint` and pinned
  `server_certificate_pem` gets its own `FirecrackerFleet` (`HostFleets`),
  registered (its capacity and heartbeat) on every reconcile pass. A local
  stack drives one Docker home host its environment configures. The operator
  leases fleet effects and fires timers only for computers on the hosts it
  drives (`ports::HostScope::Only`); service-wide passes use
  `HostScope::Every`. Each host runs its effects in lease order,
  `max_concurrent_starts` (default 1) at a time.
- `hosted_runtime_host.admitting` (default true): purchases are placed only on
  admitting hosts, and `allocation` (offers, capacity gauges) counts only
  those, so turning it off drains a host of new purchases.
- Shared hosts require distinct `COMPUTERS_CONTROL_PLANE_ID` per control plane;
  only owned instances are reconciled. Local stacks use `local-<instance>`.
- Scope Docker fleet listing to both its configured network and control-plane
  label; never reconcile foreign or unlabelled guests on shared hosts.

## Observability

One computer's first setup is one trace, rooted at the purchase (Buy computer). See the [setup trace runbook](../runbooks/computer-setup-traces.md).

- `ComputerState.provision_traceparent` holds the purchase W3C parent and
  `ComputerState.setup` (`domain::setup::SetupTimeline`) the setup milestones,
  both in the state JSON (no column). Older rows have no timeline.
- Start new worker spans with `telemetry::adopt` before entering them
  (`computer.fleet.work`, `computer.agents.effect`, `computer.timer`,
  `computer.reconcile.drift`, `computer.macrod.connected`): parented under the
  purchase while setup runs, linked to it afterwards, so later power changes
  never grow the setup trace. Already-entered callbacks use `resume` (link).
- `apply_locked` advances the timeline after each transition and exports the
  waits that ended, with their recorded start and end, through the global
  tracer: `computer.setup.create` (conversion → guest
  booting, including outbox and capacity waits), `computer.setup.boot` (→ first macrod connection) and the total
  `computer.setup`; for an agent teammate also `computer.setup.agent_handoff`
  (→ the guest daemon took the agent, `Event::AgentDelivered` from the finished hand-off) and `computer.setup.agent_start` (→ the agent
  online). Work parents under the purchase for the whole first start
  (`ComputerState::first_start`), so the hand-off joins the setup trace. They carry `computer_id`, `team_id`, `catalog_entry`, `host_id`,
  `generation` and `capacity_waited`. A rolled-back
  transaction can export a wait that a retry exports again.
- `Enrollment.traceparent` carries the setup context to macrod on a person's
  computer; an agent's setup trace reaches its start through the
  `agent.deliver` envelope's `traceparent`.
- Fleet work and agents work emit one span per claimed effect, with errors
  marked even when retry scheduling succeeds.
- Metrics: `computer.setup.phase.duration` (seconds, by `phase`),
  `computer.setup.duration` (reservation → first macrod connection),
  `computer.provisioning.duration` (the same total, unlabelled),
  `computer.effect.failures` (by phase) and `computer.firecracker.reachable`
  (0/1, by `host` and `url.template`).
- Capacity gauges, every reconcile pass: `computer.capacity.allocated` and
  `computer.capacity.total` by `scope` (`host`/`fleet`), `host_id`, `host`
  and `resource` (`sold_units`, `vcpus`, `memory_gib`, `disk_gib`). Only
  units have a total; hosts record no disk capacity. Read by
  `infra/stacks/monitoring/monitors/computer-capacity.ts`; see the
  [capacity runbook](../runbooks/computer-capacity.md).
- Usage shown to teams (Settings → Machines, CPU and memory over the last
  day): the overcommit pass keeps one reading per running computer per
  minute from the host's cgroup numbers, span `computer.usage.record`
  (`samples`, `kept`) under `computer.overcommit.host`; `computer.usage.prune`
  (`deleted`) every ten minutes; `computer.usage.read` (`computers`,
  `samples`) under `GET /team/computers/usage`. No guest agent is involved,
  and metrics carry no computer ids. Operators read per-computer series in
  Grafana instead (see [Firecracker computers](firecracker-computers.md#hosts)).
- Overcommit, every overcommit pass, by `host_id` and `host`:
  `computer.host.memory.{used,low_watermark,high_watermark,hard_ceiling}_ratio`
  (shares of host memory, so monitors compare usage with each host's own
  limits) and `computer.host.memory.report_age` (s); counters
  `computer.overcommit.refusals{reason}`,
  `computer.overcommit.hibernations{outcome}` and
  `computer.overcommit.wakes{reason, outcome}`. Spans:
  `computer.overcommit.{pass,host,hibernate,wake,wake_queue,wake_request,dispatch_wake}`
  and `computer.wake_for_prompt` in agent_harness_service.
