# Firecracker computers: rollout

How Macro computers go live on Firecracker, and how the Incus infrastructure is
retired. Firecracker is the only VM backend: no customer has used computers, so
there is no cutover, no dual backend, and no data migration from Incus.

Related: [host agent](../architecture/firecracker-computers.md),
[security model](../architecture/firecracker-computers-security.md),
[Macro computers](../architecture/macro-computers.md),
[host provisioning](../guides/firecracker-host-provisioning.md),
[Firecracker runbook](firecracker-computers.md),
[capacity runbook](computer-capacity.md).

## Rules for every step

- Creating, deploying, reinstalling or deleting a host, a Pulumi stack or
  Doppler keys needs explicit approval for that action and that environment.
  An approval for dev never covers production.
- Nothing here runs against production without its own approval and window.
- Every host and cloud resource created or retired is recorded in the
  project's resource log.

## What is behind which flag

| Flag | Gates | State during rollout |
| --- | --- | --- |
| `enable-macro-computers` (PostHog, evaluated by the backend for both the web and purchases) | Settings → Computers, Buy, the computers list and its notifications | Off for everyone except the team testing a host; computers stay behind it until launch. Dev only: `COMPUTERS_ROLLOUT_ALLOWLIST` (auth + harness Doppler dev) admits listed users without it; production refuses it at startup |

There is no backend flag. The fleet is Firecracker whenever a host row exists.
A host takes purchases only while its row's `admitting` is true, so a new host
is registered with `admitting = false` and opened after it passes the checks
below.

## 1. Merge the code

The stack lands in plan order: remove Incus, multi-host computers, the
lost-first-prompt fix, the host API and pinned TLS, the host agent, the guest
image, `FirecrackerFleet`, overcommit, provisioning, host moves,
observability, the security doc, tests and bench, and the Buy UI. Merging deploys
no host: services that read computer config start with no Firecracker host
rows, and with no rows no computer can be bought.

The temporary `COMPUTERS_FLEET=incus` parser ("retired, no fleet") stays until
dev and production have dropped that value and their `COMPUTERS_INCUS_*` keys
(teardown step 5).

## 2. First dev host

1. **Provision** with the [provisioning guide](../guides/firecracker-host-provisioning.md):
   `pulumi preview` of `infra/stacks/firecracker-host`, then, with approval,
   `pulumi up`. Install NixOS with nixos-anywhere. The NixOS module pins
   OpenZFS ≥ 2.4.1, creates `tank/firecracker`, and runs the agent with the
   host's own TLS keys. The agent itself refuses to start on OpenZFS < 2.4.1
   or with `zfs_bclone_enabled` or `zfs_bclone_wait_dirty` not 1: creates
   are dataset clones, but hibernation and golden builds still use block
   cloning ([host agent](../architecture/firecracker-computers.md), **Storage**).
2. **Connect the control plane**: pin the agent's certificate in the harness
   config, then register the host row with `admitting = false` (the column
   defaults to true). A row added this way has no `images_staged_at`: it
   takes no purchase, even once admitting, until the channel image pass has
   staged every release channel's image target and candidate on it and set
   it (`computer.channel_images.pass`, `opened`; an error is logged each pass
   once it has waited 2 h). The overcommit settings are per host and change without
   a deploy. Measured defaults for a 32 vCPU / 128 GiB host: 2 vCPUs and 16 GiB
   reserved, CPU ratio 600 %, RAM ratio 400 %, two sold per awake computer,
   memory watermarks 70 / 80 / 90 % (relieve, stop admitting and hibernate the
   idlest, never admit past), at most 8 concurrent restores per host.
3. **Publish a golden**: the agent builds one golden per (image, size) on the
   host. It boots the image, settles, checks it, snapshots it, and scans memory
   and rootfs for secrets. It refuses to publish on a hit. Its snapshot holds an
   empty `/home` of every size in the host limits; a size added later goes
   into every golden as a new snapshot within one upkeep pass.
4. **Verify before admitting**, on the dev host with the flag on for the test
   team only:
   - Buy → restore → macrod connected → first agent reply.
   - Exec and console; internet egress; no reach to the host, other VMs,
     private ranges or the metadata server.
   - Stop/start, hibernate/wake, delete; data on `/home`, nix profile and
     docker images survive stop/start and hibernate/wake.
   - Two purchases get distinct identities and each claims only its own
     pairing.
   - The host's spans and metrics reach Datadog under the host's name (see
     **Monitoring**).
5. **Turn on the agents worker**: set `COMPUTERS_AGENT_EFFECTS=true` in
   authentication-service's Doppler config wherever the computers rollout is
   on. Absent means off: released agent computers' `UndoAgentInvite` effects
   then wait in the outbox, and nothing takes the agent back or alerts.
6. **Open admission** (`admitting = true`) for the test team.

## 3. Production hosts

Same steps as dev, with production approval for each:

- **Shape**: bare metal when available (nested virtualization adds a
  first-touch cost to every restore and an idle CPU cost per VM). A durable
  Hyperdisk Balanced or pd-ssd for `tank`. Pin `min_cpu_platform`, so every
  host in a class has one CPU model and snapshots stay portable between them.
- **Network**: the agent listens only on the WireGuard tunnel address, never on
  a public address.
- **Identity**: the host's service account writes logs and metrics only.
  Guests never reach the metadata server.
- **Monitors**: activate the Firecracker monitors once a production host's
  telemetry flows (the monitoring stack is applied by hand, with approval).
- **Launch**: turn `enable-macro-computers` on in widening steps. Watch restore
  latency, create failures and host memory against the high watermark.

**Upgrading the host agent** (a NixOS rebuild of the host) restarts only the
agent; VMs keep running and it adopts them. The first start of an agent whose
goldens' snapshots lack an empty `/home` of a sold size (any agent upgraded
from one that cloned `/home` templates) adds them to every golden as a new
snapshot and then destroys and rebuilds every spare disk set, since a spare
names the snapshot it came from. Until the spares are back, creates
`zfs clone` the new snapshot directly (tens of ms slower, no other effect).
The agent also refuses to start on OpenZFS < 2.4.1 or with block cloning off
or unsafe; check `journalctl -u firecracker-host` before admitting again.

Hosts move later (for example to dedicated servers) with `zfs send` over
WireGuard: pre-copy while the computer runs, then a short cutover and one cold
boot on the new host ([host agent](../architecture/firecracker-computers.md), **Hosts**).
A hibernated computer's send also carries a full copy of the memory its
hibernation was cloned from (~350 MiB for an 8 GiB golden): block clones are
not shared across `zfs send`.

## 4. Images: publishing and rollback

- **Release unit**: a `macro-box` image version, fetched by each host from the
  signed Nix binary cache.
- **First image**: build the first published `macro-box` image from a commit
  that includes #11336, and
  publish it before the harness that checks the capability deploys. #11336's
  macrod is the first to declare `apply-agent` in its dial header; an agent
  computer whose macrod doesn't declare it fails at connect with
  `AgentUnsupported` and pages, and a second failure releases and refunds it.
- **Goldens are built per host**, not copied between hosts: a snapshot is tied
  to the host's CPU model, kernel and Firecracker version. Every build re-runs
  the secret scan and the golden checks. A warm-Chromium golden is refused on a
  non-Intel host, where Chromium starts after restore.
- **Who moves**: new purchases always restore the newest golden for their size.
  An existing computer keeps its image until an operator's rolling upgrade
  moves it: the **Firecracker image rollout** workflow (dev only for now;
  inputs: the immutable version — a release such as `macro-box/1.4.2` reuses
  that release's files — the `main` commit it is built from, the
  computer ids, batch size, idle wait and reconnect timeout). It builds
  `.#macro-box-firecracker`, publishes the files with their SHA-256 to the Nix
  cache bucket, and builds the rollout CLI. The in-VPC migrator runner verifies
  the CLI's checksum and uses it to record the upgrade.
  Subsequent rollouts of the same version and source commit reuse its
  published manifest. The harness's upgrade pass stages the image on each
  host (checked by hash),
  then gives each idle computer (no agent turn under way or queued, no screen
  open; terminal shells are not seen) a fresh
  system disk of it with its own `/home` and identity, a batch at a time. A
  failed boot, or no macrod within the timeout, rolls that computer back to
  its previous system disk and pauses the upgrade; a host that refuses, or
  fails before the computer left its own disk, leaves it there (failed) and
  pauses it too. A computer still busy at the idle deadline is skipped, never
  forced. Hibernated computers are skipped. Two hours after the idle
  deadline whatever is unfinished stops: waiting computers are skipped, and
  one still mid-upgrade is logged for an operator.
- **The image supplies the baseline runtime**: an agent teammate starts
  with the image's `macro-agent-runtime`. An eligible dev teammate can
  select a service-only bundle as described below. A harness deploy updates
  the starter seeded for new agents; existing behavior code changes through
  the agent's own land.
- **What persists**: the system disk is replaced on upgrade. `/home`, macrod and
  harnessd state and docker data live on the state disk and survive; `/etc`,
  `/root` and anything added to `/nix` do not (there is no `/nix` overlay yet).
- **Service rollback**: a new `computer_timer_kind` or `Failure` value (such
  as `agent_redeliver` or `AgentUnsupported`) can't be decoded by an older
  service. Roll forward instead of back past one, or first clear the rows
  that hold it: the due timers of the new kind, and the computers that
  failed with the new failure.
- **Rollback**: unpublish the bad image (no new purchases), then run a rolling
  upgrade back to the previous version (one the workflow published): each computer gets its previous system
  disk itself back (it is kept until the next upgrade). Nothing deletes
  goldens or images on a host yet.
- **Image releases**: the **Firecracker image release** workflow publishes
  the image `main` builds, on pushes that touch `nix/macro-box/**` or the
  flake and nightly for the rest of what the image bakes (macrod, harnessd,
  the teammate runtime). `nix/macro-box/version.json` owns major.minor and
  the workflow numbers the patch: it evaluates `.#macro-box-firecracker`,
  stops when the newest release of that major.minor has the same
  derivation (or, after a build, the same files), and otherwise publishes
  the files under `firecracker-images/macro-box/<x.y.z>/` and the record
  `firecracker-images/releases/<x.y.z>.json` (files and digests, source
  commit, derivation, the baked `@macro-inc/teammate` version). Nothing is
  overwritten; the workflow writes no database and stages nothing.
- **Channel images**: a release channel (below) also names an image
  release: `image` (its target) and `image candidate`. A channel that
  follows the newest release takes the newest image whose baked teammate
  runtime has the channel's major; `release-channel $db promote-image
  <channel> <x.y.z> --yes` sets the candidate of one that does not. Every
  30 s the harness's channel image pass (`computer.channel_images.pass`)
  stages each channel's image target and candidate on every admitting
  Firecracker host, and only those, and makes a candidate every such host
  holds the channel's image. With no admitting Firecracker host a
  candidate stays a candidate (`held_back`). A new computer is created from
  its channel's image target: the channel it is pinned to, else the default
  channel, for agent teammates' computers and everyone else's alike (an
  agent computer differs by role, not image). A pinned channel without a
  target refuses the creation for good (the team is told the setup
  failed); it never falls back to the default's image. A host that lacks
  the image refuses the creation too (`imageMissing`), which the image pass
  above makes rare: hosts open only once they hold every channel image.
  Without a default channel that has an image target the harness still
  starts, logs `new computers have no image to be created from`
  (`computers.default_channel_image_missing = true`) at startup and on
  every channel image pass while it holds (monitor
  `computers-default-channel-image-missing-{dev,prod}`), and refuses every
  creation that resolves to no image. Existing computers move only through
  the image rollout above. Local Docker computers run the locally built
  `macro-box:latest` / `macro-box-agent:latest`, not releases.
- **Moving an environment off the Doppler image keys** (`COMPUTERS_IMAGE`,
  `COMPUTERS_AGENT_IMAGE`), in this order:
  1. Give the environment a default channel with an image target (see
     **Bootstrap and break-glass** below).
  2. Deploy the harness that reads images from channels. Until step 1 is
     done it starts but refuses every new computer, and the monitor above
     fires.
  3. Only then delete `COMPUTERS_IMAGE` and `COMPUTERS_AGENT_IMAGE` from
     the environment's Doppler config: a harness still running the
     previous release requires them until it is replaced.

### Bootstrap and break-glass: setting a channel's image by hand

A channel's image target normally moves only by promotion: a candidate
becomes the target once every admitting Firecracker host holds it. That
cannot give an environment its first image when no host admits yet, nor
undo a bad target fast. `set-image` writes the target directly:

```sh
release-channel --database-url-file <file> set-image <channel> <x.y.z> \
  --actor <your name> --catalog-bucket <TEAMMATE_RUNTIME_BUCKET> --yes
```

- It refuses an image the catalog
  (`firecracker-images/releases/<x.y.z>.json`) does not have, and one whose
  baked teammate runtime is not the channel's major. Without `--yes` it only
  prints the plan.
- It leaves the image candidate alone, and stages nothing itself: the
  channel image pass stages the new target on every admitting host within
  a pass or two. Until a host holds it, that host refuses new computers
  (`imageMissing`, the team is told setup failed); for an environment's
  first image, no host is admitting yet, so nothing is refused.
- Each write is audited on the channel row: `image_target_set_by` (the
  `--actor`) and `image_target_set_at`, which `release-channel ... show
  <channel>` prints as `image <x.y.z> (set by hand by <actor> at <time>)`.
  The write also logs one warning event, `release channel image target set
  by hand` (`release_channel.image_set = true`, `channel`, `from`, `to`,
  `at`), without the actor.
- Bootstrap: `release-channel ... create <channel> --major <n> --default
  --yes`, then `set-image` it to the newest released image of that major.
- Break-glass: `set-image` the last good image; if the channel follows the
  newest image, `edit <channel> --follow-newest=false` first or the pass
  makes the bad one the candidate again.

### Service-only runtime updates in dev

Runtime releases publish themselves. Every push to `main` that touches
the runtime's inputs runs **Teammate runtime release**, which releases a
commit on `main` that is the newest release's commit or a descendant of it.
It evaluates `.#macro-agent-runtime`'s derivation and stops
without building when the newest release of `packages/teammate`'s
major.minor has it. Otherwise it builds the runtime and stops when that
newest release holds the same archive. Otherwise it publishes the bundle
under `agent-runtime-bundles/<sha>/` and the immutable record
`agent-runtime-bundles/releases/<version>.json` (`version`, `sourceSha`,
`digest`, `drvPath`, `templateContract`, `muppetApi`, `major`, `packages`)
at the next patch, so a revert to an older runtime becomes the newest
release again. `packages/teammate`'s `version` owns major.minor: the first
release of a major.minor takes it as written (patch 0), and later ones
count up the patch; nothing is committed back, and a pull request never
changes the patch. Raise the major when the starter template's dependency
fields or `muppetApi` change (the `teammate runtime version` PR check says
so), and the minor when you choose. The first release of a major pins its
template contract in `agent-runtime-bundles/contracts/<major>.json`, just
before its record; a later release of that major with another contract
fails and asks for the next major. Never delete or edit a release record
or a contract object: finding the newest patch assumes contiguous patches,
and without list permission S3 can't tell a missing key from a denied one. Prerelease versions are refused. The workflow writes no
database and updates no computer. A re-run of an old run, whose commit does
not descend from the newest release's, fails instead of releasing older
code as a newer patch; to retry, dispatch the workflow from `main`, which
releases the tip. The manual
rollout below and the release publish the same `<sha>/` bundle key: when a
build is not byte-for-byte reproducible, the second publish for that commit
fails, which is expected. The harness's release rollout pass reads the
catalog from `TEAMMATE_RUNTIME_BUCKET`
(`hosted_runtimes::domain::runtime_release`).

#### Release channels

Teammates will update by release channel. A channel is a row in each
environment's MacroDB `release_channel` table, never code or Doppler: it
tracks one runtime major and holds a target release, a candidate waiting
to become the target, whether it follows the newest release of its major,
its batch percents, whether a rollback pauses it, an optional per-computer
downtime limit, and a pause. A computer follows its own channel
(`hosted_runtime.runtime_channel`) or else the one default channel, and
`hosted_runtime.runtime_version` records the release last applied to it.
No migration seeds a channel: until an environment creates one, nothing
rolls. The harness's release rollout pass rolls each channel out (below);
it runs the same code in every environment, and the channel rows are the
only difference between them.

Channels are written with the `release-channel` CLI against one
environment's database, and only with explicit approval for a hosted
environment. Build it with
`cargo build -p hosted_runtimes --features release-channel-cli --bin release-channel`
and pass a file holding the database URL. Every write first prints the
database host and name and the change; it writes only with `--yes`, and
otherwise exits non-zero having written nothing. A bare boolean flag means
true; `--flag=false` turns it off, the same for `create` and `edit`.

```sh
db=--database-url-file=/path/to/database-url
# A default channel that takes every new 1.x release, all computers at once.
release-channel $db create stable --major 1 --follow-newest --default --yes
# A batched channel that moves only on promotion: 1 %, 10 %, 50 %, then all,
# counting a computer down for more than 90 s as failed.
release-channel $db create careful --major 1 --batches 1,10,50,100 --max-unavailable-ms 90000 --yes
release-channel $db promote careful 1.4.0 --yes
release-channel $db pin <computer-id> careful --yes   # or --default
release-channel $db pause careful --reason "rolled back on canaries" --yes
release-channel $db unpause careful --yes
release-channel $db edit careful --batches 10,100 --pause-on-rollback=false --yes
release-channel $db list
```

`promote` makes a release of the channel's major its candidate; the
operator makes the candidate the target. It is not checked against the
release catalog: check the version is released (its record under
`agent-runtime-bundles/releases/`) before promoting it. A channel that
follows the newest release refuses `promote`, since the operator would
replace the candidate; set `--follow-newest=false` first. A channel's
major never changes: move computers to a channel of the new major
instead. Pausing twice keeps the first reason; the operator pages once per
pause.

#### How a rollout proceeds

Every 30 s each replica of agent_harness_service runs
`computer.release_rollout.pass`, one `computer.release_rollout.channel`
span per channel (`channel`, `major`, `target`, `candidate`, `batch`, and
the counts `computers`, `applied`, `in_flight`, `waiting`, `excluded`,
`deferred`, `unstarted`, `started`, `promoted`, `halted`, `idle`). For each
unpaused channel:

1. A channel that follows the newest release makes the newest
   non-prerelease release of its major its candidate, when that is newer
   than both its target and its candidate. A candidate it replaces is
   settled first: not while any of its updates waits or runs, its applied
   updates are recorded, and its rollbacks pause the channel.
2. The release it rolls is the candidate, or with none the target, so a
   new computer (which keeps its image's runtime) or one that slept through
   the rollout gets the target on a later pass. The release must be in the
   catalog; one that is not pauses the channel (`<version> is not in the
   release catalog`). With no candidate, one existence check (a running
   computer not on the target, or an unsettled update) decides whether the
   pass reads the channel's computers at all (`idle` when not).
3. Its computers are the agent computers pinned to it, or for the default
   channel also those with no channel, except released ones. Each running
   computer whose recorded `runtime_version` differs gets an
   `agent_runtime_update` row tagged with the channel, the release version
   and its batch, for the release's bundle (`sourceSha`, `digest`, a
   presigned URL of `agent-runtime-bundles/<sha>/runtime.tar.zst` asked to
   last 2 hours; the task role's credentials can expire sooner, and then the
   download fails and the retry is presigned afresh). At most 4 updates of a
   channel wait or run at once (`MAX_IN_FLIGHT`), so none expires waiting
   for a claim; a batch fills as they finish. The runtime update pass runs
   each as it runs the CLI's, one at a time per replica, between the
   teammate's wakes (the guest's drain guarantees that).
4. Batches follow the channel's cumulative percents of its computers (at
   least one more computer per batch). A batch starts only when every
   computer of the batch before it applied the release, was excluded or is
   deferred, and that batch's downtime held: with `max_unavailable_ms`, the
   95th percentile of fence to online report over its applied updates must
   not exceed it. An agent not back within 30 minutes of its update counts
   as down for 30 minutes; until then the next batch waits.
5. Sleeping computers are deferred: a hibernated or stopped computer blocks
   no batch and no promotion, and starts once it runs again. An update the
   control plane refused because the computer slept before its claim is
   marked deferred (`deferred_at`): no try toward skipping the computer,
   but once it runs it still waits out the busy backoff.
6. Outcomes: `applied` records the computer's `runtime_version`. `busy`,
   `expired` and `refused` retry the computer in its batch after 5
   minutes, doubling per consecutive failure to an hour; after 3 refusals
   in a row that ended before the fence (an image older than the
   `incompatible` result refuses an incompatible bundle that way) the
   computer is skipped for the release. A refusal after the fence (an
   image older than the `busy` result timing out its drain) never counts,
   but only images built since the phase lines (#12676) report the fence:
   on an older image a busy teammate's drain timeouts count, and three in a
   row skip it for the release (it gets the next one). Move such teammates
   to a current image to avoid it. `incompatible` skips it at once. A skip is counted `excluded`
   and logged once (`release rollout skips a computer for this release`,
   with `computer_id`, `channel`, `version`, `reason`). `rolled_back` and `rollback_failed` pause the
   channel when it pauses on rollback (`<computer> rolled back <version> in
   batch <n>`); otherwise the computer is retried like `busy`.
7. A computer held for operator recovery (a `needs_operator` update not
   cleared, or an update unsettled 30 minutes past its deadline) pauses the
   channel once (`<computer> is held for operator recovery during
   <version>`), idle channels included. After an unpause that computer is
   skipped for the release; only a hold that starts after the unpause
   pauses the channel again. In production, get past a held computer by
   moving it off the channel (`release-channel $db pin <computer-id>
   <other-channel> --yes`) or clearing its hold (an image upgrade), then
   unpause: the rollout continues without it.
8. When every running computer runs the candidate or is excluded, the
   candidate becomes the target. There is no soak window.

A pause stops new updates on the channel; updates already started finish.
The pass logs once per pause, at error level with `rollout.halted = true`,
`channel`, `reason`, `version` and `paused_at`: `release channel rollout
halted` when it paused the channel, `release channel paused` for a pause it
found (an operator's). The monitor `teammate-release-channel-halted`
(`infra/stacks/monitoring/monitors/computers.ts`) alerts on
`@rollout.halted:true` over the last day, since the event is logged once.
A rollout that stalls without pausing has no monitor yet; watch the
channel span's `in_flight`, `waiting` and `started`. To resume, fix the
cause and run
`release-channel $db unpause <channel> --yes`. Evidence from before the
resume (`release_channel.resumed_at`) does not pause it again: the computer
that rolled back is retried, and the batch whose downtime was too long is
taken as passed. To give up on a candidate instead, promote another
release (or edit the channel to follow the newest) and then unpause.

**Who sees an update.** People never see runtime updates. An applied update
leaves only the teammate's own lifecycle-log row, written by the teammate on
its first boot after the update ("Updated to x.y.z from w, down N s",
`bootLine` in `packages/teammate`, #12623). `rolled_back`,
`rollback_failed` and a held computer reach only the team: the pause above,
its one `rollout.halted` event and the `teammate-release-channel-halted-{dev,prod}`
monitor, then the resume steps above. A held computer always pauses the
channel; `rolled_back` and `rollback_failed` pause it only while the channel
pauses on rollback (the default), and otherwise are retried with no page.

Local stacks run the pass too, but their S3 is a local stand-in: its presigned
URLs fail `RuntimeBundle::valid` (not HTTPS on `*.amazonaws.com`), so no
update starts locally.

To put one dev computer on one commit's runtime, dispatch
**Agent runtime rollout** from `main` with `environment=dev`, one
computer ID and a full commit SHA on `main`. The workflow publishes the
`macro-agent-runtime` built with that commit's pinned Bun lock. Its version
is the commit SHA. The immutable manifest records the archive SHA-256, the
Muppet API level and the package versions. The Namespace build job compiles
the static `agent-runtime-update` CLI from the workflow commit and uploads it
as an artifact. The in-VPC runner verifies its SHA-256 before using it to submit
the request to dev Postgres. The harness controller runs the fixed updater on
the selected Firecracker guest. Wait for the migration and every dev
controller replica's deployment before dispatching. An unfinished request
holds that computer against image upgrades and moves. Fleet reconcile and
power effects consult the hold before starting work.

The guest image must include the updater, and the live behavior must provide
the Muppet maintenance and readiness contract. The updater refuses an
inactive, crash-looping or unreceipted baseline, including an old starter
that has never reported readiness for this invocation. Repair the baseline's
chat startup before requesting an update. The updater checks the live HEAD,
last-good, Muppet API and direct dependency fields against the bundle and
the image rollback runtime. The bundle changes only the selected runtime
and the target of the workspace's `node_modules` symlink. The workspace
keeps its own Bun lock.

The dispatcher continues work already admitted while fencing new wakes. Chat
replays queued input from its persisted cursor and inbox. A firing left
pending in a maintenance handoff replays for the same scheduled occurrence.
A live drain waits for admitted schedule handlers and their persisted completion.
If a completion write fails, the invocation cannot acknowledge a drain. An
unplanned interruption before acknowledgement can redeliver the occurrence.
Ordinary restarts keep the scheduler's existing policy. A timeout releases the fence on the same process.
Unknown event sources make an invocation ineligible for a drain.

After switching the pointer, the updater restarts `macro-agent.service` and
waits for a receipt for the new systemd invocation, exact behavior revision
and requested version/digest. That receipt uses the normal `markHealthy`
check, which requires an open `macro.events.listen` stream and a successful
`macro.users.me` round trip. The updater releases queued work after the
receipt, or restores and checks the prior runtime. These receipts depend on the
selected behavior cooperating. The agent's UID can forge a receipt for its
own guest. Recovery releases a stranded fence and retries from the journal,
including after a guest reboot. The controller confirms the guest journal
has settled before accepting a terminal result. A lost or interrupted
response retains its lease for a bounded retry. The overall deadline stops
new attempts. After three failed settlement probes past the deadline, the
controller records `needs_operator` and logs a warning. The computer stays
held against moves, power actions, reconcile and new runtime updates. Team
release is refused while a runtime update is pending or needs operator
recovery. Automatic hold clearance requires a successful upgrade to a
different approved image on a running, idle guest with macrod connected.

If the guest is ineligible for an image upgrade, use manual host recovery.
After the guest's root helper `macro-agent-runtime-update status` reports
settlement and the agent is ready, clear the exact hold in dev Postgres.
Set the `computer_id` and `request_id` psql variables to the affected UUIDs
and confirm the statement returns one row.

```sql
UPDATE agent_runtime_update
SET cleared_at = now()
WHERE id = :'request_id'::uuid
  AND computer_id = :'computer_id'::uuid
  AND outcome = 'needs_operator'
  AND cleared_at IS NULL
RETURNING id, computer_id, cleared_at;
```

Service updates leave macrod and the guest running. Cached bundles
accumulate between reboots. Automatic pruning runs only at boot when the
agent cgroup is empty, since a child can survive a service restart.

If `agent.env` changes during the candidate restart or readiness wait, the
path unit's restart helper can time out after 20 seconds waiting for the
pause/restart lock. In that case the new enrollment, credentials, or
telemetry settings take effect on the next agent service restart.

The workflow reports `applied`, `refused`, `rolled_back`,
`rollback_failed`, `expired`, `needs_operator`, `busy`
(guest result 5: the agent did not drain in time, or a pause, restart,
land or commit was in progress, or it was frozen) or `incompatible`
(guest result 6: the head failed the bundle's checks). Use `journalctl -u macro-agent.service -u
macro-agent-runtime-update.service -u macro-agent-runtime-recover.service`
on the guest for invocation and rollback details. For emergency recovery on
an approved dev guest, the root command
`macro-agent-runtime-update restore-image` clears the bundle selection and
restarts only the agent service. This can interrupt the unhealthy agent.
Check that the new invocation logs its startup and becomes ready before
trying another update.

Each update is one trace under `computer.runtime_update.guest`
(`computer_id`, `update_id`, `from_version`, `to_version`, `outcome`). The
guest prints `macro-agent-runtime-phase=<phase>:start|end` lines, and the
controller opens a child span `computer.runtime_update.<phase>` for each:
`download`, `digest`, `extract` (skipped when the bundle is already
staged), `drain_wait`, `switch`, `restart_ready` and `rollback`. A phase
that never ends records `completed = false`. The controller stamps
`fenced_at` (drain start) and `restarted_at` (restart start) on the
`agent_runtime_update` row as they happen, and `from_version`. The agent's
next online report within 30 minutes of the restart (`BACK_ONLINE_WINDOW`)
stamps `back_online_at` on the computer's newest update and emits `computer.runtime_update.back_online` with `unavailable_ms`
(fence to online), `offline_ms` (restart to online) and the update's
`outcome`, which is empty while it is still verifying. A rollback restarts
the agent twice; only the first online report after the candidate's
restart counts, which is the restored runtime's when the candidate never
came up. Stamps are best
effort: a failed write logs a warning and never fails the update or the
report. In Datadog, `operation_name:computer.runtime_update.back_online`
gives p50/p95 of `@unavailable_ms` grouped by `@to_version` (an agent that
takes 30 minutes or more to come back is not in these; count updates with
`restarted_at` set and no `back_online_at` for those), and
`operation_name:computer.runtime_update.guest @outcome:rolled_back` counts
rollbacks.

## 5. Incus teardown

Ordered and gated: each step starts only after the previous one's completion
check passes, and each one that changes infrastructure needs its own approval.

| Step | Action | Done when |
| --- | --- | --- |
| 1 | A Firecracker dev host is live with a registered row and passes the checks in **First dev host** | Hosted dev works without the Incus gateway |
| 2 | Switch hosted dev's harness config and code to Firecracker. Release leftover lab computers and reservations through their normal lifecycle while Incus is still reachable. Close the old host row to purchases | No effect or job needs Incus |
| 3 | Run hosted dev on Firecracker across a normal deploy and rollback. Retire the old dev host row only after the rows that reference it are resolved. Move local stacks off Incus | No Incus consumer is left in dev |
| 4 | Remove the obsolete dev Doppler keys | No running replica reads them |
| 5 | Remove the `COMPUTERS_FLEET=incus` compatibility parser | Dev **and** production have dropped the value and their `COMPUTERS_INCUS_*` keys |
| 6 | Destroy the dedicated `computers-dev-gateway` Pulumi stack (export its state first). Delete only its own `/32` routes; shared VPC, route tables, NAT and the harness security group stay. Then remove its source | Gateway resources gone, Firecracker still reachable |
| 7 | With dev disposal approval: delete `runtime-dev-1` and, separately, its pool disk | No dev Incus VM, disk or address remains |
| 8 | **Separate production approval and window**: confirm production Incus is unused, resolve its rows, switch its config, clean its keys (steps 2–5 for production), then delete `runtime-prod-1` and its pool disk | Production Incus retired |
| 9 | Remove the `macro-computers` VPC's firewall rules, route, subnet and network, after checking no Firecracker host uses them | No Incus network remains |
| 10 | Read-only final check of instances, disks, addresses, routes, IAM objects, config keys and host rows | Nothing Incus-specific is left |

No customer data is migrated: there is none.

## Monitoring and runbooks

- Datadog monitors: `infra/stacks/monitoring/monitors/firecracker.ts` (restore
  p95, create, hibernate and wake failures, agent health, memory above the
  high watermark, reconcile drift, golden publication failures and secret-scan
  refusals) and the **Firecracker computer alerts** dashboard.
- Recovery: [Firecracker runbook](firecracker-computers.md) (agent
  down, golden refused, out of memory, slow restores, create, hibernate and wake
  failures, drift, evacuating a host).
- Capacity and overcommit: [computer capacity](computer-capacity.md).
- Purchase traces: [computer setup traces](computer-setup-traces.md).
