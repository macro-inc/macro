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
   defaults to true). The overcommit settings are per host and change without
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
     credential (a person's pairing, an agent's guest claim).
   - The host's spans and metrics reach Datadog under the host's name (see
     **Monitoring**).
5. **Turn on the agents worker**: set `COMPUTERS_AGENT_EFFECTS=true` in
   authentication-service's Doppler config wherever the computers rollout is
   on. Absent means off: released agent computers' `UndoAgentInvite` effects
   then wait in the outbox, and nothing takes the agent back or alerts.
6. **Open admission** (`admitting = true`) for the test team.

## 3. Production hosts

Same steps as dev, with production approval for each. The step-by-step
procedure for the first production host, through a staff-only smoke test, is
[agent teammates on production](agent-teammates-prod.md).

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
goldens' snapshots lack an empty `/home` of a size in the host limits (any agent upgraded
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
- **Agent images**: an agent computer runs the teammate guest daemon and no
  macrod. The harness reaches it only over `/computers/guest/ws`, so an agent
  image from before the guest cut-over can't run an agent with a newer harness:
  recreate such computers rather than upgrading them.
- **Goldens are built per host**, not copied between hosts: a snapshot is tied
  to the host's CPU model, kernel and Firecracker version. Every build re-runs
  the secret scan and the golden checks. A warm-Chromium golden is refused on a
  non-Intel host, where Chromium starts after restore.
- **Goldens stay warm**: the harness's goldens pass (every 60 s, every
  environment, span `computer.goldens.ensure`) builds, on every admitting
  Firecracker host, any golden of each family's desired image in new
  computers' shape that the host lacks. It covers a host added later
  (ready within a minute plus a build) and a golden a host lost; a release
  is staged, goldens included, before it can be desired. It
  logs a failed golden as an error without building it again (a create or an
  image upgrade retries it), and it cannot stage files, so a host lacking
  the image is logged (`image_missing`) until an image upgrade stages it
  there. Placement does not look at goldens.
- **Old goldens go**: the goldens prune (every 10 minutes, span
  `computer.goldens.prune`) deletes, on every Firecracker host, the goldens
  of images no family needs (not desired, not the release before or any
  after the desired one, not the open upgrade's) that nothing on the host
  uses; the host refuses one still cloned or in use. See [Pool full of old
  goldens](firecracker-computers.md#pool-full-of-old-goldens).
- **Who moves**: new purchases always restore the newest golden.
  An existing computer keeps its image until an operator's rolling upgrade
  moves it: the image convergence pass, once the image is its family's
  desired one. The **Firecracker image rollout** workflow sets it (inputs:
  `dev` or `prod`, the immutable version, the `main` commit it is built
  from; on weekdays it also runs for dev on its own, as
  `macro-box/<UTC date>n` from `main`). It refuses a
  commit where `packages/teammate`'s `bun run check` (typecheck and tests)
  fails, before building anything. It builds
  `.#macro-box-firecracker`, publishes the files with their SHA-256 to the Nix
  cache bucket, and builds `teammates_admin`. Whatever the build job built
  (also when it failed or timed out) is pushed to the Nix binary cache, so the
  next build substitutes it; a cold cache can take hours, within the job's
  five-hour limit. Its roll-out job, with only the environment's
  `TEAMMATES_OPERATOR_KEY` (from agent-harness-service's Doppler `dev` or
  `prd`; prod only from `main` by a repository admin or maintainer), verifies
  the CLI's checksum, then runs `images publish`, `images wait-staged` and
  `images set-desired` for both families.
  Subsequent rollouts of the same version and source commit reuse its
  published manifest. For a manual rollout to named dev computers, use the
  [`image-upgrade` CLI](../../crates/ai/teammates/hosted_runtimes/cli/AGENTS.md#image-upgrades)
  with a verified dev database URL file and confirm the target. Its
  `--manifest` is a JSON object with `image` (the immutable image version)
  and `sources` (an array of objects). For each entry in the published
  `files.json` object's `files` array, put the entry (`name`, `sha256`, and
  `bytes`) in `file` and the compressed artifact's host-accessible HTTPS
  address in `url`.

  An upgrade stages the image on the hosts of the named computers and on every
  admitting Firecracker host (checked by hash), has each build the image's
  golden for every shape new
  computers are created in (`new_computer_shapes`) and for the shapes of the
  upgrade's computers on it, and rolls only once all of them are ready; a
  golden that fails to build fails the upgrade before any computer is
  touched, as a failed staging does. Every admitting host gates the upgrade:
  one that cannot be reached holds it in staging until the deadline. So a
  rollout prepares every host new computers land on even when none of its
  computers is there, and neither those creates nor its replacements wait on
  a golden build. It then gives each idle computer (no agent turn under way or queued, no screen
  open; terminal shells are not seen) a fresh
  system disk of it with its own `/home` and identity, a batch at a time. A
  failed boot, or no daemon connection within the timeout, rolls that computer back to
  its previous system disk and pauses the upgrade; a host that refuses, or
  fails before the computer left its own disk, leaves it there (failed) and
  pauses it too. A computer still busy at the idle deadline is skipped, never
  forced. Hibernated computers are skipped. Two hours after the idle
  deadline whatever is unfinished stops: waiting computers are skipped, and
  one still mid-upgrade is logged for an operator.
- **The image carries no runtime**: a guest with none (a new computer, or one
  just upgraded to a new image, which resets the selection) is sent
  `runtime.install` of the environment's desired runtime when its daemon
  connects, before its agent starts. With no desired runtime set, agents don't
  start: set one (`teammates_admin runtime set-desired`). Newer runtimes arrive
  through the release rollout below, so a teammate-only change on `main` never
  changes the image. A harness deploy updates
  the starter seeded for new agents; existing behavior code changes through
  the agent's own land.
- **What persists**: the system disk is replaced on upgrade. `/home`, macrod,
  guest daemon (its credential) and harnessd state and docker data live on the state disk and survive; `/etc`,
  `/root` and anything added to `/nix` do not (there is no `/nix` overlay yet).
- **Service rollback**: a new `computer_timer_kind` or `Failure` value (such
  as `agent_redeliver`, or the `daemon_missing` and `restart_daemon` renames) can't be decoded by an older
  service. Roll forward instead of back past one, or first clear the rows
  that hold it: the due timers of the new kind, and the computers that
  failed with the new failure.
- **Image changes that need a recreate**: an agent computer enrolled before
  one of these cannot take an image built after it by upgrade (its daemon's
  stored state or protocol no longer fits); recreate it.
  - #14162 (2026-12-05): `deployment.json` gains a required `environment`.
    First image: `macro-box-agent/2026-12-05y`.
  - #14165 (2026-12-05): guest protocol 1 to 2. The harness refuses older
    daemons; an upgrade reaches them only with #14168, and only when the
    stored state still fits.
- **Rollback**: unpublish the bad image (no new purchases), then run a rolling
  upgrade back to the previous version (one the workflow published): each computer gets its previous system
  disk itself back (it is kept until the next upgrade). Nothing deletes
  goldens or images on a host yet.

### Service-only runtime updates in dev

Runtime releases publish themselves. Every push to `main` that touches
the runtime's inputs runs **Teammate runtime release**, which releases a
commit on `main` that is the newest release's commit or a descendant of it,
through `teammates_admin runtime publish` straight to the bucket with the
workflow's key (`hosted_runtimes_core::runtime_publish`; no control plane
writes releases). It evaluates `.#macro-agent-runtime`'s derivation and stops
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
(`hosted_runtimes_core::runtime_release`).

#### Release channels

Teammates will update by release channel. A channel is a row in each
environment's MacroDB `release_channel` table, never code or Doppler: it
tracks one runtime major and holds a target release, a candidate waiting
to become the target, its batch percents, whether a rollback pauses it,
and a pause. With `follow_newest`, the rollout pass makes the newest
release of the channel's major its candidate whenever that release is newer
than what the channel rolls, and rolls it in the channel's batches; without
it, the rollout moves only on promotion. `max_unavailable_ms` is stored but
not acted on yet. An
update's own `applied` (the guest daemon saw the new runtime start and its chat
answer) is what passes a batch. A computer follows its own channel
(`hosted_runtime.runtime_channel`) or else the one default channel, and
`hosted_runtime.runtime_bundle` and `runtime_digest` record the bundle last
applied to it, and `runtime_version` the release that bundle was, if any.
No migration seeds a channel: until an environment creates one, nothing
rolls. The harness's release rollout pass rolls each channel out (below);
it runs the same code in every environment, and the channel rows are the
only difference between them.

Channels are written with `teammates_admin channels`, which calls
agent_harness_service's internal `/internal/release-channels` routes with
the environment's `INTERNAL_API_KEY`: the harness holds the database and
the release catalog, so the operator needs neither database nor AWS
access. A hosted environment needs explicit approval. A command that
changes what computers run (`set-candidate`, `set-target`, `promote`,
`resume`, `edit`, `pin`) prints the change and goes ahead only once the
channel's name (or the computer's id) is typed.

```sh
admin() {
  doppler run --project agent-harness-service --config dev -- \
    cargo run -p teammates_admin -- --env dev channels "$@"
}
# A default channel, all computers at once.
admin create stable --major 1 --default
# A batched channel: 1 %, 10 %, 50 %, then all.
admin create careful --major 1 --batches 1,10,50,100
admin set-candidate careful 1.4.0   # roll it in batches
admin promote careful               # or make the candidate the target now
admin set-target careful 1.3.2      # a rollback: target at once, no candidate
admin pin <computer-id> --channel careful   # or --default
admin pause careful --reason "rolled back on canaries"
admin resume careful
admin edit careful --batches 10,100 --pause-on-rollback false
admin edit stable --follow-newest true   # roll each new release of its major
admin list
```

`set-candidate` and `set-target` take only a release of the channel's
major that is in the release catalog (its record under
`agent-runtime-bundles/releases/`); the harness refuses any other version.
`promote` moves only the candidate it read, and only while the channel is
unpaused. `edit` is refused when the settings changed since it read them.
A channel's major never changes: move computers to a channel of the new
major instead. Pausing twice keeps the first reason; the operator pages
once per pause.

#### How a rollout proceeds

Every 30 s each replica of agent_harness_service runs
`computer.release_rollout.pass`, one `computer.release_rollout.channel`
span per channel (`channel`, `major`, `target`, `candidate`, `batch`, and
the counts `computers`, `applied`, `in_flight`, `waiting`, `excluded`,
`deferred`, `unstarted`, `started`, `promoted`, `halted`, `idle`,
`locked_elsewhere`). Each channel's pass holds its rollout lock (a Postgres
advisory lock on `release-rollout:<channel>`): a replica that finds it held
skips the channel (`locked_elsewhere`), and no update of the channel is
claimed while it is held, so one replica's pass never acts on reads another
changed. For each unpaused channel:

1. The release record and the presigned bundle URL are read from S3
   before the pass takes the lock; under the lock it reads the channel
   again and acts only while it is unpaused and still rolls that release.
2. The release it rolls is the candidate, or with none the target, so a
   new computer (which installs the desired runtime first) or one that slept through
   the rollout gets the target on a later pass. The release must be in the
   catalog; one that is not pauses the channel (`<version> is not in the
   release catalog`). With no candidate, one existence check (a running
   computer not on the target, or an unsettled update) decides whether the pass reads the channel's computers at all (`idle`
   when not).
3. Its computers are the agent computers pinned to it, or for the default
   channel also those with no channel, except released ones. What a computer
   runs (its bundle, and the release it was) is written with the outcome of
   the update that applied it (any channel's, or the CLI's, whose bundle need
   be no release) or with the guest's applied first install
   (`runtime.install`), and cleared when
   its image changes, when a rollback fails, or when a lease takes over an
   update whose earlier lease may have reached the guest: the rollout then
   rolls its release to it again, which a guest already on it answers at
   once. Each running computer whose bundle is not the release's
   (`sourceSha` and `digest`, whatever release name it was recorded under)
   gets an
   `agent_runtime_update` row tagged with the channel, the release version
   and its batch, for the release's bundle (`sourceSha`, `digest`, a
   presigned URL of `agent-runtime-bundles/<sha>/runtime.tar.zst` asked to
   last 2 hours; the task role's credentials can expire sooner, and then the
   download fails and the retry is presigned afresh). At most 4 updates of a
   channel wait or run at once (`MAX_IN_FLIGHT`), so none expires waiting
   for a claim; a batch fills as they finish. The runtime update pass runs
   each as it runs the CLI's, one at a time per replica, between the
   teammate's wakes (the guest's drain guarantees that). A computer whose
   guest is running a `runtime.install` or another `runtime.update` (a
   `hosted_runtime_guest_command` with no outcome, before its deadline) sits
   the pass out: nothing starts on it and it counts toward nothing
   (`guest_busy` on the pass's span), unless that update is the rollout's own.
   A running, awake computer whose daemon is not connected sits the pass out
   the same way (`daemon_disconnected`): an update sent to it would sit
   unsettled until its deadline.
4. Batches follow the channel's cumulative percents of its computers (at
   least one more computer per batch). A batch starts only when every
   computer of the batch before it applied the release, was excluded or is
   deferred. `applied` is the guest daemon's own readiness receipt (the new
   runtime started and its chat answered before it said so); the agent's
   later online report only times the update's downtime and gates nothing.
5. Sleeping computers are deferred: a hibernated or stopped computer blocks
   no batch and no promotion, and starts once it runs again. An update the
   control plane refused because the computer slept before its claim is
   marked deferred (`deferred_at`): no try toward skipping the computer,
   but once it runs it still waits out the busy backoff.
6. Outcomes: `applied` records the computer's bundle and release. `busy`,
   `expired` and `refused` retry the computer in its batch after 5
   minutes, doubling per consecutive failure to an hour; after 3 guest
   refusals in a row the computer is skipped for the release. A computer
   that runs the release's bundle is done whatever its last try
   said (one refused while its first install landed is not retried).
   `incompatible` skips it at once. A skip is counted `excluded`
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
   moving it off the channel (`teammates_admin channels pin <computer-id>
   --channel <other-channel>`) or clearing its hold (an image upgrade),
   then resume: the rollout continues without it.
8. When every running computer runs the candidate or is excluded, the
   candidate becomes the target. There is no soak window.

A pause stops new updates on the channel: queued updates that have not
reached their guest are deferred at their claim, not tried, and start again
only once the channel rolls their release; updates already started finish.
So is a queued update whose computer was pinned to another channel, or
unpinned from a channel that is not the default, before its claim.
A pass that read the channel before a pause, a new candidate or a settings
change writes nothing from that read (no promotion, no pause, no update
started): the next pass reads it again.
The pass logs once per pause, at error level with `rollout.halted = true`,
`channel`, `reason`, `version` and `paused_at`: `release channel rollout
halted` when it paused the channel, `release channel paused` for a pause it
found (an operator's). The monitor `teammate-release-channel-halted`
(`infra/stacks/monitoring/monitors/computers.ts`) alerts on
`@rollout.halted:true` over the last day, since the event is logged once.
A rollout that stalls without pausing has no monitor yet; watch the
channel span's `in_flight`, `waiting` and `started`. To resume, fix the
cause and run
`teammates_admin channels resume <channel>`. Evidence from before the
resume (`release_channel.resumed_at`) does not pause it again: the computer
that rolled back is retried after its backoff; a computer held for
operator recovery is skipped for the release. To give up on a candidate
instead, set another candidate (or a target) and then resume.

Local stacks run the pass too, on their Docker computers, against
LocalStack: `xtask_local` points `TeammateRuntimeBucketUrl` at LocalStack
in-network (`OVERRIDE_TEAMMATE_RUNTIME_BUCKET_URL`), the harness presigns
there path-style, and each Docker computer's enrollment names that origin,
the only plain-http one a guest daemon accepts. A computer downloads only from
the origin its enrollment named, which the daemon records at its claim
(`/var/lib/macrod/runtime-bucket-url`); without that record it refuses every
bundle. Recreate a local computer whose enrollment named no origin.

To put one computer on one commit's runtime, dispatch
**Agent runtime rollout** from `main` with `environment` (`dev` or `prod`),
one computer ID and a full commit SHA on `main`. The workflow publishes the
`macro-agent-runtime` built with that commit's pinned Bun lock. Its version
is the commit SHA. The immutable manifest records the archive SHA-256, the
Muppet API level and the package versions. The Namespace build job compiles
a static `teammates_admin` from the workflow commit and uploads it as an
artifact. The roll-out job verifies its SHA-256, then runs
`teammates_admin runtime update --wait` against that environment's control
plane with its `TEAMMATES_OPERATOR_KEY`, read from agent-harness-service's
Doppler config (`dev` or `prd`); a prod dispatch must come from `main` by a
repository admin or maintainer. The harness checks the bundle against its bucket and records the
request. The same command works by hand
(`runtime update --computer <id> --request <file> --wait`;
`runtime status <id>` reads an outcome). The harness controller sends the guest daemon
`runtime.update` over its socket. Wait for the migration and every dev
controller replica's deployment before dispatching. An unfinished request
holds that computer against image upgrades and moves. Fleet reconcile and
power effects consult the hold before starting work.

The live behavior must provide the Muppet maintenance and readiness
contract. The guest daemon's update refuses an
inactive, crash-looping or unreceipted baseline, including an old starter
that has never reported readiness for this invocation. Repair the baseline's
chat startup before requesting an update. It checks the live HEAD,
last-good, Muppet API and direct dependency fields against the bundle. The bundle changes only the selected runtime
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

After switching the pointer, the daemon restarts `macro-agent.service` and
waits for a receipt for the new systemd invocation, exact behavior revision
and requested version/digest. That receipt uses the normal `markHealthy`
check, which requires an open `macro.events.listen` stream and a successful
`macro.users.me` round trip. The daemon releases queued work after the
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
different approved image on a running, idle guest with its daemon connected.

An update the guest never started can be abandoned through the control plane,
never by hand in SQL. Use it when a request sits unsettled on a computer whose
guest daemon is disconnected (the lease keeps renewing until the deadline)
and the hold blocks something that can't wait, such as removing the agent
(release answers 500 while the update is pending):

```sh
teammates_admin --env dev runtime status <update id>
teammates_admin --env dev runtime abandon <update id> --reason <recreate|other>
```

It asks for the update id typed again (`--yes` skips that) and is audited
with its reason. It ends the request as `abandoned` (stamping `finished_at`)
and releases its lease, so the computer is no longer held. It is refused
(exit 6) once the controller recorded any step of the update (`fenced_at`,
`restarted_at`, `from_version` or `back_online_at`): a started transaction
finishes or rolls back on the guest, so never abandon a fenced update. An
update that already ended is a conflict (exit 5), including one held as
`needs_operator`, which `runtime clear-hold` clears after recovery (below). When a lease ever held the
request, the guest may have been sent it, so what the computer runs is
recorded as unknown and the rollout updates it again. A lease holder's late
stamps or outcome for an abandoned update are ignored. The release rollout
counts an abandoned update as no try, like a deferral: it neither counts
toward skipping the computer nor applies the release, and the computer is
retried after a backoff. `runtime status <id>` shows `abandoned` and who
abandoned it, when and why, from the audit log.

If the guest is ineligible for an image upgrade, use manual host recovery.
After the guest daemon's `runtime.status` (the selection under
`/home/.macro-agent-runtime/current`, no `transaction.json` left) shows
settlement and the agent is ready, clear the exact hold through the control
plane, never by hand in SQL:

```sh
teammates_admin --env dev runtime clear-hold <update id>
```

It asks for the update id typed again (`--yes` skips that) and is audited. It
stamps `cleared_at` on that update only while it ended `needs_operator`;
clearing a cleared hold again answers cleared and keeps the first time. A
pending update, or one that ended any other way, holds nothing to clear (a
conflict, exit 5): abandon a pending one instead, if its guest never started
it.

Service updates leave the guest daemon and the guest running. The guest
daemon prunes retired bundles at boot, before each runtime transaction and
after each update, keeping any bundle a process in the agent's cgroup still
runs from, since a child can survive a service restart.

If `agent.env` changes during the candidate restart or readiness wait, the
path unit's restart helper can time out after 20 seconds waiting for the
pause/restart lock. In that case the new enrollment, credentials, or
telemetry settings take effect on the next agent service restart.

The workflow reports `applied`, `refused`, `rolled_back`,
`rollback_failed`, `expired`, `needs_operator`, `busy`
(the agent did not drain in time, or a restart, land or commit was in
progress), `incompatible` (the head failed the bundle's checks) or
`abandoned` (an operator ended it before the guest started it). An `agent_runtime_update` binary built before `busy`
and `incompatible` existed fails on them with "invalid runtime update
outcome"; run one built from the deployed commit. A guest's `refused` names
its reason (`runtime status <id>` prints it after the outcome, `--json` as
`refusal`; stored in `agent_runtime_update.refusal`, and on the
`computer.runtime_update.guest` span), such as `agentInactive` or
`noReadinessReceipt` (repair the baseline's chat startup), `digestMismatch`
or `notFromBundleOrigin` (the request is wrong), or `agentRunning` and
`alreadyInstalled` (an install that should be an update);
`teammate_guest_protocol::runtime::RuntimeRefusal` lists them all. A refusal
with no reason is the control plane's own (the computer slept, or its guest
can't update). Use `journalctl -u macro-agent.service -u teammate-guest.service` on the
guest for invocation and rollback details. Restarting `teammate-guest.service`
runs its recovery (`guest recover-runtime`), which restores a journaled
transaction's previous runtime and restarts the agent on it. Check that the new
invocation logs its startup and becomes ready before trying another update.

Each update is one trace under `computer.runtime_update.guest`
(`computer_id`, `update_id`, `from_version`, `to_version`, `outcome`). The
guest daemon reports its steps as typed progress and opens a child span
`teammates.guest.runtime.<phase>` for each, in the same trace:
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
- A computer that gave up (status failed): after fixing the cause,
  `teammates_admin --env <env> computers retry <computer-id>`; a conflict
  (exit 5) means it has not given up.
- Capacity and overcommit: [computer capacity](computer-capacity.md).
- Purchase traces: [computer setup traces](computer-setup-traces.md).
