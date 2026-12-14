# Teammates control plane

Status: proposed (2026-12-04). Owner: agent teammates.

## Why

Operators change agent-teammate infrastructure through hand SQL, CLIs that
hold a database URL, CI jobs that fetch database secrets, and Doppler edits,
and several of those paths only work in dev. Prod cannot be run that way:
every path that needs `macro-db-prd` in CI or a `psql` session against prod
is a path we would have to open for prod. This proposes one control plane,
the same in every environment: operators and CI state what they want through
one typed internal endpoint, and reconcilers in agent_harness_service make it
so.

## Inventory

What changes control-plane state today outside the service that owns it.
"Fixed by" names the part of the design below that removes it.

| Area | Where | Mechanism | Changes | Fixed by |
| --- | --- | --- | --- | --- |
| Hosts | `docs/runbooks/agent-teammates-prod.md` (register, admitting on and off) | hand SQL | `INSERT`/`UPDATE hosted_runtime_host` | `Hosts::Register`, `Hosts::Edit` |
| Hosts | `docs/runbooks/computer-overcommit.md` | hand SQL | RAM allocation, watermarks, admitting | `Hosts::Edit` |
| Hosts | `docs/runbooks/firecracker-computers.md` (drain) | names a path that does not exist | admitting off | `Hosts::Edit` |
| Computers | `docs/runbooks/firecracker-computers.md`, `agent-teammates-prod.md` (move, retry) | curl with the internal key | a move, a retry | `Computers::Move`, `Computers::Retry` |
| Runtime updates | `docs/runbooks/firecracker-computers-rollout.md` (recovery hold) | hand SQL against dev | `agent_runtime_update.cleared_at` | `Runtime::ClearHold` |
| Current image | `agent-teammates-prod.md`; read in `services/agent_harness_service/src/config.rs` | Doppler edit + redeploy | `COMPUTERS_IMAGE`, `COMPUTERS_AGENT_IMAGE` | `desired_state.image` + `Images::SetDesired` |
| Image upgrades | `.github/workflows/firecracker-image-rollout.yml` | CI fetches `macro-db-dev`; dev-only input and guards | upgrade rows | the `Images` commands, then the convergence pass |
| Image upgrades | `crates/ai/teammates/hosted_runtimes/cli/src/bin/image_upgrade/main.rs` | Manual CLI with a verified dev RDS URL file and write confirmation | upgrade rows | goes with the `Images` commands |
| Image upgrades | `services/agent_harness_service/src/computers.rs` | env switch: the upgrade pass runs only in dev | — | #13418 (fixed) |
| Runtime update | `.github/workflows/agent-runtime-rollout.yml` | dev-only guards; Doppler download of dev's `INTERNAL_API_KEY` | one computer's update | environment secret; guard dropped |
| Runtime update | `tooling/teammates_admin/src/runtime.rs` | `Environment::Develop` only | — | dropped: one computer's update is allowed anywhere, typed confirmation in prod is the computer id |
| Mail | `tooling/teammates_admin/src/mail.rs` | CLI with `DATABASE_URL` + provider key (email-service Doppler) | mailbox release, orphan delete | `Mail` via email_service |
| Release channels | `teammates_admin channels` | already internal routes; run with `doppler run --config dev` | — | `Runtime::SetDesired` over the default channel, set to all at once |
| Proxies, redeliver | `teammates_admin` `proxies`, `computers` | already internal routes; run with `doppler run --config dev` | — | moved onto `/internal/admin` |
| Rollout gate | `crates/ai/teammates/hosted_runtimes/outbound/src/rollout_allowlist.rs` | env switch (`COMPUTERS_ROLLOUT_ALLOWLIST`, refused in prod) | which teams get computers | out of scope here (product rollout, not control plane); noted |
| Image runtime pin | `nix/macro-box/image-runtime.json` | committed file | runtime baked into an image | gone at the guest cut-over: a guest with no runtime installs the desired one |
| Stale doc | `agent-teammates-prod.md` (`image_upgrades_allowed`) | doc | — | fixed in #13418 |

Read-only hand SQL in the prod runbook (host, computer and agent counts)
becomes `Hosts::List` and `Computers::Show`. No workflow sets the dev image on
a schedule today; agent provisioning has no hand path (it is #13197's).

## Design

### One endpoint, one algebraic command

agent_harness_service serves `POST /internal/admin`. The body is an
`AdminCommand`; the answer is an `AdminOutcome`, or an `AdminError` with its
status. Each enum level has its own internal tag (`area` on the root,
`command` or `outcome` on the area's enum), so the JSON is flat:
`{"area": "runtime", "command": "setDesired", ...}`. They are `camelCase`,
`utoipa::ToSchema`, and matched exhaustively on both sides: no string verbs
and no per-command routes.

**Who may call it.** The first version takes the internal API key
(`InternalOnly`), like the routes it replaces. That key is shared by every
internal service, and with the hosts and images areas it would let any of
them register or admit a host in prod, which today takes an approved
database write. So before `Hosts` or `Images` writes run in prod, the route
moves to its own credential and policy (`OperatorOnly`: a separate
`TEAMMATES_OPERATOR_KEY` held by the harness, the GitHub `prod` environment
and operators, and nothing else). Each request then also names its actor (the
GitHub run, or the operator), which goes on the span and in an append-only
`teammates_admin_audit` row (actor, command, target, reason, whether it was a
dry run, outcome, time). Prod
writes also need the GitHub `prod` environment's required reviewers.

```rust
#[serde(tag = "area", rename_all = "camelCase")]
enum AdminCommand {
    Runtime(RuntimeCommand),    // the desired runtime; one computer's update
    Images(ImageCommand),       // published images, the desired image
    Hosts(HostCommand),         // list, register, admitting, overcommit
    Computers(ComputerCommand), // show, move, retry, redeliver, clear a hold
    Proxies(ProxyCommand),      // import, status, drain
    Mail(MailCommand),          // list, release, delete-orphan
    Agents(AgentCommand),       // a stub until #13197 lands
}

#[serde(tag = "command", rename_all = "camelCase")]
enum RuntimeCommand {
    Desired,
    SetDesired { choice: RuntimeChoice /* Newest | Version */, expected: Option<Version> },
    Update { computer: ComputerId, bundle: RuntimeBundle, confirm: ComputerId },
    Status { id: Uuid },
    Abandon { id: Uuid, reason: AbandonReason /* Recreate | Other */, confirm: Uuid },
}
```

Each area's enum, its outcome and its handler live in the crate that owns the
area (`hosted_runtimes` for runtime, images, hosts and computers; `team_agents` for proxies; `agent_mailbox` for mail).
A small new crate, `teammates_control`, holds the root `AdminCommand` /
`AdminOutcome`, the command types of areas whose owning crate is too heavy
for the CLI to depend on (mail, whose crate pulls in Kafka), one port per area
(`fn run(&self, command) -> impl Future<Output = Result<Outcome, AdminError>>`),
and the inbound router; agent_harness_service composes it. The CLI depends on
the command types, never on an adapter, and maps its own clap commands onto
them.

Rules every command keeps:

- **Compare-and-set.** A write that replaces state names what it was decided
  from: the desired version it replaces, a host's settings as read (never an
  `updated_at` that passes bump themselves). A write whose guard no longer
  holds is answered `AdminError::Conflict` naming the current state and
  changes nothing. Exempt, by nature: reads; creates (guarded by the name's
  uniqueness); and commands that are the same whatever the state, such as a
  pause.
- **Typed confirmation.** A destructive command (one computer's update, a
  drain, a mail release) carries `confirm`: what the operator typed, which the
  handler compares with the command's own id. It catches a typo, not a
  script: `--yes` fills it from the argument. It applies in every
  environment.
- **One environment.** The handler acts on its own environment. Nothing in a
  command names one, and nothing branches on `Environment`: what differs
  between dev and prod is data (the desired runtime and image, host rows).
- **No content out.** Outcomes carry ids, versions, states, times and counts;
  never a presigned URL, a credential, mail or a prompt.
- **Mail stays in email_service.** It holds the mail provider key and
  `agent_mailbox`. The harness forwards `AdminCommand::Mail` to email_service's
  internal gRPC API (`email_service_rpc::MailAdmin`, the same commands) under
  its mTLS identity, with the trace context, so the operator still sees one
  endpoint and the harness never holds the provider key. `teammates_admin`'s
  `mail` feature and its `DATABASE_URL` go away. `mail list` keeps reporting
  other environments' mailboxes on the shared provider account as
  `other-env`, read-only: it changes only its own.
- **Service-to-service routes stay.** `/internal/computers/agents/{user_id}/wake`
  keeps its path and requires the internal key. Mail wakes go through
  `crates/ai/teammates/teammate_events`. The operator routes
  `teammates_admin` calls today move onto `/internal/admin`:
  `/internal/release-channels*`, `/internal/runtime-updates*`,
  `/internal/browser-proxies/*`, `/internal/computers/{id}/{move,moves,retry}`,
  `/internal/computers/{id}/agent/redeliver`, `/internal/agents/{id}/redeliver`.

### The CLI is a thin client

`teammates_admin` keeps its subcommands, but each clap variant converts
straight into an `AdminCommand` (`impl From<cli::Runtime> for RuntimeCommand`,
tested), the CLI reads the guard it needs with a `Show` first, asks for the
typed confirmation, sends one request and prints the outcome. It reads only
`ENVIRONMENT` (to pick `AgentHarnessServiceUrl`) and the key. No
`DATABASE_URL`, provider key or AWS credential; it builds musl-static with no
features.

### Desired state: one runtime and one image, every computer at once

For now there is no rollout: no batches, no candidate or promotion, no pause
state machine. Each environment has one desired runtime and one desired
image, and the harness converges every computer onto them.

| Desired state | Stored in | Converged by |
| --- | --- | --- |
| The runtime: one release of any major per environment, or `newest` (the newest non-prerelease of any major) | the default release channel's target, set all at once (batches `[100]`, `follow_newest` for `newest`, no pause on rollback); the channel's major moves with its target | the release rollout pass (exists): every computer off the target is due at once, four in flight at a time (`MAX_IN_FLIGHT`, a load cap on the hosts, not a rollout stage) |
| Published images | new `image_release` rows (version, source commit, files with SHA-256), written by `Images::Publish` from the image workflow | — (catalog) |
| The image, per family (`macro-box`, `macro-box-agent`) | new `desired_image` row per family (version, set at, set by) | new convergence pass: every running computer on another image gets an `image_upgrade`; new purchases boot it |
| A host's admitting, RAM allocation, watermarks | `hosted_runtime_host` (exists) | admission and overcommit passes (exist) |
| Proxy pool | `browser_proxy` rows (exists) | proxy drain pass (exists) |
| Mailboxes | agent_mailbox rows (exists) | email_service mailbox reconcile (exists) |
| Teammate resources | #13197 | #13197's reconciler; `Agents` area later |

A computer whose update or upgrade fails is logged on its span and tried
again on the next pass; nothing pauses. The pass's span counts `converged`,
`started`, `failed` and `skipped` (asleep, held by a move).

`Runtime::SetDesired` writes the default channel's target directly, refusing
only a version the release catalog lacks. Any major is allowed: a major bump
never strands an environment on a channel that cannot roll it, and the only
compatibility gate is the guest updater's brain check (exit 6,
`incompatible`), which refuses a release a teammate's brain can't run. The channel
machinery from #13393 stays only as that storage: its candidate, promotion,
batches, pause and per-computer pins are unused, and a follow-up deletes them
(and `teammates_admin channels`). Image versions are data in Postgres, never
Doppler: the image a new computer boots is `desired_image`, so moving dev and
later prod is the same command against two harnesses.

The image needs more care than the runtime, because today it is read once:

- **Read per use.** The harness builds its guest images and goldens from
  `COMPUTERS_IMAGE` / `COMPUTERS_AGENT_IMAGE` at startup. They move behind a
  port that reads `desired_image` on each purchase and each pass (no cache), so
  every replica agrees as soon as the row changes. `xtask_local` seeds the
  local row, so the env vars do not survive as a local special case.
- **Ready before it is desired.** `Images::SetDesired` stages the image on every
  admitting host and builds its goldens (the existing staging), and switches
  `desired_image` only once every admitting host has it; until then it answers
  the staging state, and it fails with the host that could not stage.
- **One writer of upgrades.** The convergence pass is the only thing that
  starts image upgrades (the workflow's manual start goes), under one advisory
  lock like `lock_rollout`, so replicas never both start one. An upgrade
  references its `image_release` row instead of copying digests and URLs.
- **No surprise fleet upgrade.** The first deploy carries no row, and with no
  row the pass upgrades nothing and purchases keep reading the env vars. An
  operator runs `images set-desired` with today's image once per environment
  (a no-op for the computers already on it); the env vars go only after the
  rollback baseline no longer reads them
  (`.agents/rules/config-and-service-urls.md`).
- **One computer's runtime update** stays allowed in every environment, but
  only for a version in the release catalog, so a bundle cannot bypass it.

### CI

Workflows build and publish artifacts (bundles to S3, image files to S3),
then call `teammates_admin` against the target environment's harness with that
environment's internal key, fetched from a GitHub environment secret, not a
Doppler download:

- Teammate runtime release: `teammates_admin --env prod runtime publish` publishes the
  bundle and its release record straight to the bucket, with no harness:
  releases are build artifacts every environment reads. `follow_newest` on
  the default channel makes it desired (#13848), or `runtime set-desired`.
- Agent runtime rollout: `teammates_admin runtime update` for one computer,
  any environment.
- Firecracker image rollout: publishes the files, then `images publish`
  and `images set-desired`; no computer list, batch size or wait.
- Dev image cadence: the same workflow on a schedule, `environment: dev`.

No workflow holds `macro-db-*`, `DATABASE_URL`, or a Doppler token for a
service config; the `== dev` guards go, replaced by GitHub environment
protection rules on `prod`.

### Observability

The router opens `teammates.admin` per command with `area`, `command`, the
target ids (computer, host, version), `outcome`
(`ok` or the `AdminError` kind) and the actor (the GitHub run id or the
operator). The CLI sets up no tracer, so the request starts the trace; the
actor field is what ties a CI run to it. Each reconciler round is its own span
with converge and drift counts (CS-22 for errors).

### Tests

- Domain tests per command in each owning crate, against fakes (guard hit,
  guard miss, confirmation mismatch, refused).
- One round-trip test in `teammates_control`: every `AdminCommand` variant
  (enumerated with `strum::EnumIter` on a discriminant) serializes, parses
  back equal, and reaches its handler through the router with a fake area.
- CLI parse tests: each subcommand line becomes the expected `AdminCommand`.

## Plan, in stacked PRs

1. This doc.
2. `teammates_control`: `AdminCommand`, `AdminOutcome`, router, span,
   round-trip test, with the `Runtime` area (`Desired`, `SetDesired` over the
   default channel, `Update`, `Status`). The CLI's `runtime` calls it.
3. `Hosts` (list, register, edit with a settings guard); the runbooks' hand
   `INSERT`s and `UPDATE`s go.
4. `Computers` (move, retry, redeliver, clear a hold) and `Proxies` onto
   the endpoint; the operator routes listed above go, the wake route stays.
5. `Mail` behind email_service's internal route; the CLI's `mail` feature and
   `DATABASE_URL` go.
6. `image_release`, `desired_image`, `Images` commands, the per-use image
   port and the image convergence pass (on the image upgrade machinery,
   without computer lists or a manual start);
   `COMPUTERS_IMAGE` / `COMPUTERS_AGENT_IMAGE` leave Doppler after the
   rollback baseline.
7. `OperatorOnly`: the operator key, the actor and the audit row, before any
   prod `Hosts` or `Images` write.
8. Workflows: environment secrets for the operator key, no Doppler download,
   no `== dev` guards.
9. Delete the unused channel machinery (candidate, promotion, batches, pause,
   pins) and `teammates_admin channels`.

Each step updates the docs it makes stale: `tooling/teammates_admin/AGENTS.md`
(its Doppler and mail `DATABASE_URL` recipes), `services/agent_harness_service/AGENTS.md`,
`crates/ai/teammates/hosted_runtimes/AGENTS.md` and the runbooks whose hand SQL it removes.

## The teammate guest daemon

Status: built (2026-12-07).
The control plane above is how operators reach
the harness; this is how the harness reaches an agent teammate's computer.

### Why

The harness reaches an agent computer today through four mechanisms:

- macrod's `/runtime/ws` socket, which an agent computer uses only to deliver `ApplyAgent`;
- root shell commands over the fleet's exec, such as `macro-agent-runtime-update submit`, whose
  stdout lines the harness parses with nom;
- `sh -c` scripts over exec for the screen take-over and the clipboard;
- bash daemons the guest runs itself, such as the browser network.

None of it is typed end to end. Each piece has its own credential, and macrod carries a
person computer's whole client (ACP, triggers, herdr, self-update) onto a computer that uses
none of it.

**Target:** no macrod on an agent computer. One daemon, `teammates_admin guest serve`,
holds one typed socket to the harness, and the harness sends it typed commands.

**No compatibility.** Existing agent computers are killed and recreated when the cut-over lands.
There is no period with two sockets, no fallback to macrod, and no second credential.

### What macrod and the scripts do on an agent computer, and what replaces them

| Today | Where | End state |
| --- | --- | --- |
| Enrollment: MMDS (root) → `macrod enroll` claims a harness pairing (`/harness-pairings/{id}/claim`), writes `mhns_` to `~/.macrod/macrod.toml` (macro), marker `/var/lib/macrod/enrolled` (generation), `telemetry.env`, `runtime-bucket-url` | `crates/ai/macrod/cli/src/enroll.rs` | The daemon enrolls (below); no harness pairing, no `macrod.toml` |
| Presence: macrod dials `/runtime/ws`; `MacrodConnected`/`Disconnected` drive setup, `AgentStartDue`, wake readiness, `macrod_misses` → `restart_macrod` | `hosted_runtimes` lifecycle, `agent_harness_service/src/computers.rs` | The daemon's socket: `GuestConnected`/`GuestDisconnected`; `restart_macrod` becomes restarting the daemon (fleet root exec, kept for that) |
| `ApplyAgent` → `/run/macro-agent-inbox` → root `macro-agent-apply` → `agent.env` + `browser-network.env` | `agent_env.rs`, `_agent-inbox.nix` | `agent.deliver`: the daemon installs both files itself; inbox and apply unit go |
| Runtime update: fleet root exec of `macro-agent-runtime-update submit` (bundle JSON on stdin), `systemd-run` transaction, nom-parsed `phase=`/`result=` lines, `status` probe | `configured_fleet/runtime_update.rs`, `files/agent-runtime-update` | `runtime.update` and `runtime.status`: the transaction in Rust in the daemon, typed progress and outcome |
| First runtime: the image's pinned release (`image-runtime.json`, `getFlake` of its commit) | `_image-runtime.nix` | `runtime.install` on first connect, of the environment's desired runtime; the image pin goes |
| Screen take-over: `sh -c` `TELL_SCRIPT`/`RELEASE_SCRIPT` over exec (driver file, `screen-driver.json`); clipboard secrets over exec | `computers/screen/guest_files.rs`, `clipboard_secrets.rs` | `screen.take`, `screen.release`, `clipboard.check` (step 7) |
| Screen stream: `socat … TCP:127.0.0.1:5901` over fleet exec | `computers/screen/tunnel.rs` | Stays on fleet exec: bulk bytes on the host's vsock path, not the control socket |
| Browser network: `agent-browser-net` (bash, gost) leases with `MACRO_BROWSER_NETWORK_KEY` over HTTP | `files/agent-browser-*` | `browser.lease` pushed by the harness on the socket; the daemon runs gost as `macro-browser-net`; the browser network key goes (step 8, as built below) |
| Home Manager rebuild after an image update | `files/home-rebuild` | `home.status` in the daemon's hello; `home.rebuild` on demand; the boot unit stays (it needs no harness) |
| Wake | host restore + `macro-restore` | Unchanged; readiness is the daemon's hello |
| ACP sessions, model probes, `AgentsChanged`/triggers, herdr panes, self-update, `detect-agents`, the Claude ACP adapter, harnessd sign-in | macrod, harnessd | Dropped on agent computers: the harness already refuses them there |
| Operator exec | fleet exec | Unchanged; the protocol has no generic exec |

### Protocol

The types live in a new small crate, `teammate_guest_protocol` (serde, uuid, chrono and strum
only), which both the harness and the daemon depend on with no adapters. It is not
`teammates_control`, which pulls `hosted_runtimes` and with it sqlx, axum and AWS into the
daemon's build. `RuntimeUpdateProgress`, `RuntimeUpdateOutcome` and the runtime phase list move
into it, and `hosted_runtimes` re-exports them: one copy, not a mirror (CS-69). The types follow
`AdminCommand`'s rules:

- internally tagged per level (`area`, then `command`);
- `camelCase`, `deny_unknown_fields`;
- empty struct variants for field-less commands;
- matched exhaustively on both sides.

```rust
struct Envelope<Body> { id: Uuid /* v7, idempotency key */, traceparent: String, deadline: Duration /* from receipt */, body: Body }

#[serde(tag = "area")]
enum GuestCommand {
    Agent(AgentCommand),         // deliver { environment, browserNetwork }, remove
    Runtime(RuntimeCommand),     // install { bundle }, update { bundle }, status { id }
    Screen(ScreenCommand),       // take { driver }, release {}
    Clipboard(ClipboardCommand), // check {} (as built; the plan said put { secret })
    Browser(BrowserCommand),     // lease { setting } | none {}
    Home(HomeCommand),           // rebuild {}
}
enum GuestFrame { Hello(Hello), Progress { id, progress }, Outcome { id, outcome }, Event(GuestEvent) }
// harness → guest besides commands: Ack { id } for each outcome it recorded
```

- **Hello first.** The guest's first frame carries:
  - the protocol version and the daemon's own build (version and commit), so a stale daemon
    is visible;
  - the capabilities it serves;
  - the image, the enrollment generation, the selected runtime and the Home Manager status.

  The harness never sends a command whose capability the hello did not list, and it closes
  on an unknown version.
- **One outcome.** Every command ends in exactly one `Outcome` echoing its `id`.
  - Long commands (`runtime.install`, `runtime.update`, `home.rebuild`) send typed `Progress`
    frames first. Runtime progress reuses `RuntimeUpdateProgress` and the phase list.
  - The guest dedupes on `id`. After a reconnect, a repeated id gets the running command's
    progress or its stored outcome, never a second run.
  - The deadline is relative to receipt, so neither side trusts the clock of a VM just
    restored. Past it, a command still running finishes and is reported. The harness's own
    wait is what times out.
- **Outcomes outlive a replica.** A long command can outlast the replica that sent it.
  - The harness persists each command it sends by envelope id (a `guest_command` row, as
    `agent_runtime_update` rows hold runtime updates today). Whichever replica holds the
    socket when the outcome arrives records it against that row and acks the id.
  - The guest keeps every outcome until it is acked, and replays unacked ones after its hello
    on each reconnect. An outcome sent into a dying socket is not lost.
- **One long command per kind.** Dedupe by id covers a retry of the same command. A second
  `runtime.*` or `home.rebuild` with a new id while one runs is answered `busy`, as the
  updater's exit 5 is today.
- **Events.** `GuestEvent` is what the guest reports unasked, such as the browser network
  falling back to direct, or the agent stopping.
- **Credentials in transit.** `agent.deliver` and `clipboard.put` carry credentials, so frames
  are never logged.
  - Spans carry ids, versions, counts and outcome kinds, never content.
  - The outcome of a credential-carrying command is a kind (`installed`, `refused`), never
    an echo of what it was given.

### Enrollment and the socket

- **The daemon enrolls, as root.** It reads `macro.enrollment` from MMDS, which only root
  reaches, or the Docker file. It claims a computer credential with the enrollment's one-time
  secret at `POST <agent_harness_url>/computers/{id}/guest/claim`. That is a new route in
  `hosted_runtimes`; there is no harness pairing.
- **The credential.**
  - `mgc_…`, bound to the computer id and the enrollment generation. The harness stores only
    its hash, as user API keys are stored.
  - A claim of a newer generation revokes the older credential, and so does `Destroy`. The
    harness closes a live socket whose credential is revoked, rather than only refusing the
    next upgrade.
  - The right secret for the current generation is always granted, even again. A re-claim
    revokes that generation's earlier credential and issues a new one, so a daemon that
    crashed between the answer and writing the credential recovers. The secret is in MMDS
    only until the harness removes it, so holding it still proves the computer. There is no
    "already claimed" answer: 401 is a wrong secret, 410 a stale generation.
  - Stored in `/home/.system/teammate-guest/credential` (root, 0600, on the data disk, masked
    from the agent sandbox).
  - A newer generation (reprovisioning) claims again, as macrod's marker does today. The
    telemetry and bucket URLs come from the same enrollment and are written beside it.
- **One socket per computer.**
  - The daemon dials `wss://<agent_harness_url>/computers/guest/ws` with the credential on
    the upgrade (`Authorization: Bearer`). Never the operator key; never anything the agent
    holds.
  - The harness routes commands through the existing runtime bus to the replica holding the
    socket, as `DeliverAgent` is routed today.
  - Heartbeats both ways every `GUEST_HEARTBEAT` (15 s). A socket silent for `GUEST_GRACE`
    (`DAEMON_GRACE`, 3 min) is a miss, as macrod's is now.
- **Nothing local.** The daemon serves no local socket or port, so the agent and its tools
  can't talk to it.
  - Its state and credential are under paths the agent sandbox masks.
  - The agent's own channel to Macro stays its key from `agent.env`.
- **As built (step 3, dark).**
  - The claim logic and storage live in `hosted_runtimes_core::guest`. Both routes are
    served by `agent_harness_service` (`computers/guest.rs`).
  - A claim waits at most 2 s for the enrollment guard, which the operator holds through
    the fleet's create. Past that it answers 503 with `Retry-After: 2`, changing nothing.
  - Close codes beyond the contract's: 45 s of silence closes 4408, and a first frame that
    is not a hello (or is malformed) closes 4400. A hello whose `generation` is not its
    credential's closes 4401; the daemon re-claims only if its enrollment is newer.
    `GUEST_GRACE` remains the lifecycle's miss, for when the lifecycle reacts to the socket.
  - A revoked credential's socket closes (4401) at the holding replica's next presence
    renewal, within 10 s. A socket another replica took over closes 4409 the same way.
- **As built (step 4a, harness side, dark).**
  - `hosted_runtimes::domain::guest::command`: `GuestCommands::send` refuses a command
    whose capability the presence row's hello lacks, records it in
    `hosted_runtime_guest_command` by envelope id (computer, capability, deadline,
    traceparent, sent, progress, outcome, ack times; never the body), forwards it, and
    waits. A retry with the same id renews the row, or returns its recorded outcome.
  - The envelope rides the runtime bus as a `ForwardGuestCommand` to the replica the
    presence row names. One for a socket it no longer holds, or can't send on, is published
    undelivered (`NotConnected`). Progress and outcomes are published on
    `agent-harness.guest-command.<id>`. The waiter subscribes, then reads the row, again on
    every resubscribe, so an outcome it wasn't subscribed for is still seen.
  - The holding replica records a `progress` or `outcome` frame against the row before it
    publishes. It acks an outcome after the row is written. A replayed outcome keeps the
    first and is acked again; one for no known command is acked, so the guest stops
    replaying it.
  - `outbound::guest_runtime_update` implements `GuestRuntimeUpdate` with `runtime.update`,
    using the update's id as the envelope id and a 15-minute deadline. Settled means no
    runtime command on the computer lacks an outcome. The rollout still uses fleet exec.
  - Spans: `teammates.guest.send` (computer, command id, capability, outcome kind,
    `wait_ms`), then `teammates.guest.forward`, `.progress` and `.outcome`, parented on
    the envelope's traceparent (frames read it from the row).
  - Retention: every 10 minutes an operator pass first expires commands still without
    an outcome 5 minutes past their deadline (from the last `sent_at`): it records the
    harness's own outcome `{"area": "expired"}`, so they read as settled. Every waiter
    has given up by its deadline; a retry of the id gets `GuestCommandError::Expired`
    (a runtime update then ends `expired`). A guest outcome after that is acked but not
    kept: the first outcome written wins. The pass then deletes rows whose outcome is
    over 7 days old, except each computer's newest row of each capability. Both work
    1000 rows per transaction, and concurrent replicas skip each other's rows. Span
    `teammates.guest.command_retention` (`expired`, `deleted`).

### Privileges

The daemon runs as root, because its jobs need it:

- installing credentials the agent reads only through `LoadCredential`;
- swapping runtime bundles under `/home/.macro-agent-runtime`;
- running gost as `macro-browser-net`;
- writing the screen driver the agent must not;
- restarting the agent's units.

It is confined by its unit rather than by a second helper:

- `ProtectSystem=strict` with `ReadWritePaths` for exactly those directories, and
  `ProtectHome=tmpfs` with binds of the agent's home and `/home/.system/teammate-guest`.
- `CapabilityBoundingSet` limited to `CAP_CHOWN CAP_DAC_OVERRIDE CAP_FOWNER CAP_SETUID
  CAP_SETGID CAP_KILL`.
- `NoNewPrivileges`, and no inbound sockets.
- It drives systemd over the system bus, as root needs no polkit.

Splitting it into an unprivileged socket holder and a root helper would add a local IPC
surface the agent could reach, for little gain over a confined root unit.

### The image

- **One image for both roles.** The Firecracker image stays one image for people and agents.
  `macro-restore` already writes the role.
  - `macrod-enroll`, `macrod` and `harnessd` become wanted only by a person target.
  - `teammate-guest.service` is wanted only by `macro-agent.target`.
  - An agent computer never starts macrod, and a person's never starts the daemon.
- **The binary.** `.#macro-box-teammate-guest` builds `teammates_admin` without `mail` in
  the pruned workspace, as `.#macro-box-macrod` is built. The operator subcommands ride along
  and need credentials the computer doesn't have.

### Observability

- The daemon exports spans to the enrollment's telemetry intake.
- Each command is a span (`teammates.guest.<area>.<command>`) parented on the envelope's
  `traceparent`, so a harness pass, its command and the guest's work are one trace.
- Runtime phases are child spans.
- The harness side opens `teammates.guest.send` with the computer, the command, the outcome
  kind and the wait.

### Order, in small PRs

Everything before the cut-over is dark: built and tested in a VM test and on a local stack,
but no agent computer depends on it.

1. This section.
2. `teammate_guest_protocol`: the types (with the runtime update types moved in and re-exported
   by `hosted_runtimes`) and a round-trip test of every variant.
3. The daemon's enrollment, claim route, socket, hello, heartbeat and the harness's
   `/computers/guest/ws` with bus routing.
4. `runtime.update`, `runtime.status` and `runtime.install`: the transaction in Rust, first,
   since it replaces the most bash and the only nom-parsed protocol.
5. `agent.deliver` and `agent.remove`.
6. **Cut-over.** Agent images drop macrod (role-gated units). The harness serves agent
   computers only through the daemon (`GuestConnected` in the lifecycle, `AgentUnsupported`
   and the apply-agent accept go). The image runtime pin goes.
   - **Alerts move with it.** The presence renames (`MacrodConnected`/`Disconnected`,
     `macrod_misses`, `restart_macrod`) land in the same PR. The log texts alerts key on
     (`computer needs an operator`, `infra/stacks/monitoring/monitors/computers.ts`) keep firing
     for the guest's misses, so no alert goes quiet.
   - **What survives.** Agent computers move by an image upgrade, not a fresh computer: the
     root disk is replaced, the data disk (`/home`) stays, and the harness bumps the
     enrollment generation so the new daemon finds an enrollment to claim. The agent keeps
     its brain checkout, browser profile (its logins), state and Home Manager generations,
     which `home-rebuild` switches again. A computer that can't take the upgrade is
     recreated, and loses only what its brain hadn't pushed and its browser logins.
7. `screen`, `clipboard` and `home` commands; the exec scripts go.
8. `browser.lease`; `agent-browser-net` and the browser network key go. (Done.)
9. Delete what the cut-over left: the inbox and apply units, the updater script, macrod's
   agent-only paths in the harness. (Done: the cut-over deleted most of it, step 9 the rest.)

### As built: the guest's runtime commands (step 4, guest side, dark)

- The daemon serves `runtime.update` and `runtime.status` and lists only those two
  capabilities; `runtime.install` waits for the image pin to go. Code:
  `tooling/teammates_admin/src/guest/{commands,runtime}.rs`.
- `runtime.update` checks the bundle with `well_formed()`, asks the updater's `status`
  first (a pending transaction is `busy`), then runs `macro-agent-runtime-update submit`
  with the bundle on stdin, exactly as the harness's fleet exec did. The daemon parses its
  `phase=`, `from=`, `reason=` and `result=` lines with nom into `Replacing`, `Fenced`
  (at `drain_wait`), `Restarted` (at `restart_ready`) and one `finished` outcome. `from`
  is reported as the updater said it, `image` included. A missing updater (exit 127) is
  `refused`.
- A run with no result and no `from=` line never reached the selection (another
  transaction took the unit or the lock first): `busy`.
- A run with a `from=` line and no final result line was interrupted: the daemon asks `status` until the
  updater's own recovery settles (at most 10 minutes). Then it reports `applied` if the
  bundle is selected, else `rolledBack`, or `rollbackFailed` if recovery never settles.
- The selection is the updater's `current` symlink under `/home/.macro-agent-runtime`
  (absent: the image's runtime, `None`). `runtime.status` and the hello's `runtime` both
  report it.
- The script sits behind a `RuntimeTransaction` trait, which step 4c's Rust
  transaction implements in its place.
- Outcomes are kept in `outcomes/<id>.json` (0600) under the daemon's state until acked,
  and replayed after every hello. A running command's id answers with its latest progress.
  A daemon restart forgets running commands, and the updater's lock then answers a repeat
  `busy`.
- Spans: `teammates.guest.runtime.update` / `.status`, parented on the envelope's
  `traceparent`. Each phase is a child span (`teammates.guest.runtime.<phase>`). The
  reason (at most 200 characters), `from_version`, `interrupted` and `deadline_passed`
  are fields.

### As built: the transaction in Rust (step 4c, dark)

- The daemon runs the update transaction itself (`RustTransaction`,
  `tooling/teammates_admin/src/guest/transaction*`); the script driver and its nom
  parser in the daemon are gone. It keeps the script's semantics and on-disk formats
  (the `lock`, `current`, `transaction.json`, `image-system`, the fence and the
  receipts), so the two exclude each other until the script is deleted.
- Boundaries are traits with fakes in the tests: `AgentService` (`systemctl show` /
  `restart`; zbus is not a workspace dependency), `AgentView` (every read of what the
  agent can write, as the agent in a `systemd-run` unit with the script's inspection
  properties: no network, no namespaces, git with no checkout configuration or hooks),
  and `BundleDownload` (reqwest, no redirects, 512 MiB, 100 s). Extraction is in
  process (zstd, tar): files, directories and symlinks that stay inside, no setuid,
  2 GiB, sealed read-only. The archive is deleted once extracted, and every extracted file
  is synced and dropped from the page cache (`POSIX_FADV_DONTNEED`): a VM's cached pages
  stay charged to its host, and the agent reads only part of a bundle.
- The prune removes every bundle but the selection, a journaled transaction's previous
  one, and any a process in the agent's cgroup (or below it) still runs from: its
  executable, working directory or a mapped file is in it (the agent's unit is
  `KillMode=process`, so an earlier runtime's children outlive a restart). The daemon
  lists the cgroup's processes; `AgentView::scan_processes` reads their `/proc` entries as
  the agent, in the inspection unit, so no capability is needed, and compares their paths
  with the bundles directory as strings (the agent binds it at its own path; the
  inspection unit doesn't). A process the scan can't read (a non-dumpable one), or doesn't
  see while the daemon does (`ProtectProc` hides non-dumpable ones), keeps every bundle
  that time, as does a failed scan or an unreadable selection or journal. It runs at boot,
  at the start of every `runtime.*` transaction, and at the end of every update, as
  `teammates.guest.runtime.prune` with `processes`, `unreadable`, `removed`, `in_use`,
  `failed` and `outcome`.
- Bundles download only from `RuntimeBundle::valid` against
  `/var/lib/macrod/runtime-bucket-url`. Unlike the script, no file means refused (no
  deployed-bucket fallback): agent computers are re-enrolled at the cut-over.
- `guest recover-runtime` is the daemon unit's `ExecStartPre`. Its first run since
  boot (a marker on `/run`) with the agent stopped is the boot: it resets a selection a
  changed image retired, restores a journaled transaction's selection and the schedule
  replay, and prunes. Any later run restarts the agent on the restored runtime. This
  replaces `macro-agent-runtime-boot`, `-recover` and `unfence`. A recovery that falls
  short releases the fence, and the next `runtime.*` reconciles first and answers
  `busy`. Unlike the script's `OnFailure=`, a daemon stopped mid-transaction leaves the
  fence up until it starts again.
- `runtime.install` is served and listed: refused unless the agent is stopped (an update's
  job) or once another bundle is selected; otherwise staged, checked against a brain
  that survived on the data disk, and selected.
- Verified by `macro-box-guest` (an applied update, a digest refusal, a rollback, an
  install refusal, and a daemon killed mid-restart rolled back by its next start,
  against a fake agent in the agent's sandbox).
- Still live: the image ships the script and its units, and the harness updates agent
  computers by fleet exec of it. The cut-over deletes `files/agent-runtime-update`,
  `agent-runtime-files.py`, the `macro-agent-runtime-{update,recover,boot}` units, the
  harness's nom parser (`configured_fleet/runtime_update.rs`), and orders the agent
  after the daemon's `ExecStartPre`.

### As built: agent.deliver (step 5, dark)

- The daemon serves and lists `agent.deliver` and `agent.remove`
  (`tooling/teammates_admin/src/guest/agent.rs`). It writes the files
  `macro-agent-apply` writes: `agent.env` (macro's, 0600) and `browser-network.env`
  (root's, 0600), in the same `KEY="value"` lines macrod stages. Each file is
  staged beside its target and renamed over it, and only when it changes. The
  browser network's file goes first, and an empty `browserNetwork` removes it.
- The image's path units still do the restarts, as they do after
  `macro-agent-apply`: a changed `agent.env` restarts the agent, and a changed file
  restarts the browser network. A rotated browser network key alone doesn't restart
  the agent. `remove` deletes both files first, so the agent's condition keeps it
  down, then `systemctl stop`s it.
- Refusals are typed (`refused` with `malformed`, `browserNetworkKeyInEnvironment`,
  `browserNetworkWithoutKey`, `tooLarge`, nothing changed). A write or stop that
  fails is `failed`. The name and one-line rules moved into
  `teammate_guest_protocol::command::Environment`, and `hosted_runtimes`' `AgentEnvKey`
  uses them.
- Spans: `teammates.guest.agent.deliver` / `.remove`, parented on the envelope's
  `traceparent`. Fields: variable counts, each file's change (`Written`,
  `Unchanged`, `Removed`), the outcome. Never a value.
- The unit binds `macro.box.macrodStateDirectory`, the real `/var/lib/macrod`. On
  the data disk that is `/home/.system/macrod`, which `ProtectHome=tmpfs` would
  otherwise hide. The runtime bucket's origin is read from the same directory.
- Not carried over: the setup trace `macro-agent-apply` installs at
  `/run/macrod/agent-traceparent`. The cut-over decides whether the deliver
  envelope's `traceparent` takes its place. The inbox and apply units stay until
  step 9. Verified by `macro-box-guest`: a deliver, a refusal and a remove.

### As built: the cut-over (step 6, with step 9's deletions)

Agent computers run no macrod. The harness reaches them only through the
daemon's socket, and fleet exec only for the screen, the clipboard, harnessd
sign-ins and restarting the daemon.

- **The image.** `macrod-enroll`, `macrod` and `harnessd` are wanted only by a
  person's computer, and skip themselves on an agent's (the host service's
  enrollment restart and DockerFleet's create retry still name them).
  `teammate-guest.service` is on for every agent (no enable option) and skips
  itself on a person's. `macro-agent` wants and is ordered after it, so its
  `ExecStartPre` (`guest recover-runtime`) has run; it does not require it, so a
  daemon restart leaves the agent running. Deleted: `files/agent-runtime-update`,
  `agent-runtime-files.py`, the `macro-agent-runtime-{update,recover,boot}` units,
  `_agent-inbox.nix` (`macro-agent-apply`, the inbox), `test-docker-agent-inbox.sh`,
  `_image-runtime.nix`, `image-runtime.json` and the `macro.box.agent.runtime` pin.
- **No image runtime.** `macro-agent` starts only once a runtime is selected
  (`/home/.macro-agent-runtime/current`). A changed image still resets the
  selection at boot, now to none, as `record_image` clears what the computer
  runs (`runtime_bundle`, `runtime_digest`, `runtime_version`). A
  hello that names no runtime is a guest that needs one: the replica holding its
  socket sends `runtime.install` of the environment's desired runtime
  (`runtime_admin::desired_bundle`, the default channel's target) under a lock on
  that socket, and the agent's hand-off waits for it. `runtime.install` answers
  `applied` for the version already selected, and restarts the agent once it
  selects one (`agent.env`'s condition keeps it down until delivered). An
  applied install records its bundle and release as what the computer runs
  (`record_first_runtime`, only while it records nothing), so the release
  rollout sends no update to the bundle it already runs.
- **Presence.** An admitted socket applies `GuestConnected`; its close applies
  `GuestDisconnected` only when the socket was still its computer's (`disconnected`
  says so), so a replaced socket is no miss. They share macrod's transitions:
  `daemon_connected`, `daemon_misses`, the `daemon_missing` timer, `DAEMON_GRACE`
  and `RestartDaemon` (two migrations rename the stored timer kind, state keys
  and queued effects, with no aliases; temporary triggers rewrite the previous
  release's writes during the deploy, dropped the release after), which restarts `teammate-guest.service` on an agent's computer
  and `macrod.service` on a person's over fleet root exec. The page still logs
  `computer needs an operator`. A macrod connecting on an agent's computer
  changes nothing. `AgentUnsupported` and the apply-agent accept are gone.
- **Delivery.** `Effect::DeliverAgent` publishes a hand-off naming the computer.
  The replica holding its socket issues the environment (kept per socket, so a
  repeated hand-off re-sends the same key), installs the first runtime if
  needed, and sends `agent.deliver` through `GuestCommands`
  (`AgentEnrollment::deliver_command` splits the browser network's key and
  addresses from the agent's file). An operator's redelivery answers whether the
  guest installed it. The harness no longer sends macrod `ApplyAgent`; step 9
  removed the protocol message and macrod's handling.
- **Runtime updates.** The operator's updates (the CLI's and the rollout's) go
  through `GuestSocketRuntimeUpdate` (`HostFleets::with_guest_commands`); the
  fleet-exec updater and its nom parser are gone, and so is DockerFleet's root
  exec.
- **Enrollment.** On a claim the daemon writes the enrollment's runtime bucket
  origin (`/var/lib/macrod/runtime-bucket-url`) before storing its credential.
  It writes no `telemetry.env`: only macrod read it; the daemon exports from its
  stored deployment and the agent from `agent.env`.
- **The setup trace.** The first `agent.deliver` per boot writes its envelope's
  `traceparent` to `/run/macrod/agent-traceparent`, which `start-agent` reads as
  `macro-agent-apply`'s copy was.
- **Image upgrades.** The daemon's credential and generation live on the data
  disk, so the new image's daemon reconnects with them; no generation bump is
  needed. A computer from before the cut-over has no daemon state and is
  recreated, per "No compatibility".

### As built: typed runtime refusals (protocol 2)

- A runtime command's `result` is internally tagged (`{"outcome": "refused",
  "reason": "noReadinessReceipt"}`), and a refusal names its
  `teammate_guest_protocol::runtime::RuntimeRefusal`: one variant per refusal
  the daemon makes (the request and its origin, the lock and selection, each
  staging and archive failure, an inactive or unreceipted baseline, a changed
  behavior or baseline while draining, and the install-only `agentRunning` and
  `alreadyInstalled`). No free text crosses the socket. The daemon's span keeps
  `reason`: a refusal's string form, or fixed text for `busy` and
  `incompatible`.
- `PROTOCOL_VERSION` is 2: the old `result` (a bare string) no longer decodes,
  so the harness closes a guest that speaks 1 rather than drop its outcomes.
  No guest of protocol 1 is kept (agent computers are recreated on dev; prod
  has none). A daemon's stored outcomes of protocol 1 are unreadable and
  skipped; a recorded `hosted_runtime_guest_command` outcome of protocol 1
  fails to decode on a retry of its id.
- The harness records it: `agent_runtime_update.refusal` (text, set only on a
  `refused` outcome; a refusal the control plane made itself has none), on the
  `computer.runtime_update.guest`, `teammates.guest.send`,
  `teammates.guest.outcome` and `teammates.guest.first_runtime` spans as
  `refusal`, and in the `runtime update completed` log.
  `teammates_admin runtime status <id>` prints it after the outcome, and
  `--json` has it as `refusal`.

### As built: screen, clipboard and home (step 7, protocol 3)

- **Commands.** `screen.take { drive }` and `screen.release { drive, handBack }`
  (`ScreenDrive`: the 24-hex drive id, the driver's display name, the start
  in Unix ms; `HandBack`: the end and the note), `clipboard.check {}` and
  `home.rebuild {}`, each with its capability, all listed by the daemon.
  `Debug` leaves the name and note out; outcomes are kinds (`taken`,
  `released`, `superseded`, `failed`; `clear`, `secret`, `failed`;
  `rebuilt`, `current`, `noConfiguration`, `failed`, `busy`).
- **Clipboard: a check, not a put.** The harness never puts a secret on the
  clipboard: the teammate's secrets capability does, in the guest, and marks
  it. What the exec script did, and `clipboard.check` does, is say whether a
  mark still holds, before the relay passes the clipboard to a driver.
- **Daemon** (`tooling/teammates_admin/src/guest/agent_home*`, `--agent-home`
  config). It writes what the scripts wrote, macro's and 0644: the display
  gate's `driver` (first), `screen-drive.json` and `screen-driver`; a
  hand-back writes the record, removes the advisory and opens the gate only
  while the advisory is gone or names its drive (else `superseded`). The
  agent can write its home, so the unit binds the whole home (which the
  agent can't replace) rather than a directory in it, and the daemon opens
  everything below it through no symlink (one `openat` `O_NOFOLLOW` per
  component; never `openat2`, which the unit's `RestrictSUIDSGID` seccomp
  filter refuses with `ENOSYS`), reads only regular files, and replaces files by a staged
  file created anew. `home.rebuild` restarts `macro-home-rebuild.service`
  (the teammate's own rebuild, in its sandbox, under its lock), which now
  also switches after `switch-failed`; the outcome is read from the status
  around it (`active` before: `current`; `none`: `noConfiguration`; the unit
  running: `busy`). Spans: `teammates.guest.screen.take` / `.release`
  (`drive_id`), `teammates.guest.clipboard.check` (`marks`),
  `teammates.guest.home.rebuild` (`status_before`, `status_after`).
- **Harness.** `GuestScreen` (`computers/screen/guest_screen.rs`, the
  `DriverSignal`) and `GuestClipboardSecrets` send through `GuestCommands`,
  with the gate, the take-over's refusal and the hold unchanged: a take-over
  counts only on `taken` (15 s deadline); a computer with no agent and no
  guest has nothing to tell; hand-backs go from the same worker, latest per
  computer, with bounded retry on transient disconnect/failure that cancels
  immediately on a newer take-over, newer hand-back, or shutdown; a clipboard check has 3 s and anything but `clear` holds the
  clipboard. Span names stay (`computer.screen.tell`, `.driver_file`,
  `.clipboard`), with `screen.outcome`. A hello whose home is
  `switchFailed` is sent `home.rebuild` once per computer and image on a
  replica (`teammates.guest.home_rebuild`). Deleted: `guest_files.rs` and its
  scripts, the clipboard's `CHECK_SCRIPT`, and `record_harness` (the
  `harness-id` file, written only after a harnessd connect, which agent
  computers no longer make; `screen.identify` below writes it now).
- **Harness id.** macrod's connect recorded `hosted_runtime.harness_id`
  (`set_harness`), so it stayed NULL on cut-over agent computers. That broke
  the captcha's take-over link and the web screen view's computer match
  (`computer.harnessId`). A granted guest claim now records it in the
  claim's transaction: the live `harnesses` row the enrollment pairs by
  `computer_id`. Migration `20261206000000_hosted_runtime_harness_backfill`
  fills it where it is NULL and is idempotent. The Claude sign-in refresh
  reads `awake_person_computers`, which leaves agent computers out because
  they run no harnessd.
- **`screen.identify { harnessId }`.** The captcha reads `state/harness-id`,
  which nothing wrote on a cut-over computer. A guest listing
  `screenIdentify` is sent that same harness on every connect
  (`teammates.guest.screen_identify`, through
  `HarnessService::computer_harness`). The daemon writes the id plus a
  newline through the same safe replace, and only when the id changed
  (`teammates.guest.screen.identify`: `harness_id`, `changed`; outcome
  `identified` or `failed`). It adds a capability: no protocol bump and no
  stored state change. It reaches a computer through a harness deploy and an
  image upgrade.
- **Extensible capabilities.** The hello's list decodes into
  `Capabilities { known, unknown }`: an unknown name is recorded on
  `teammates.guest.connect` (`unknown_capability_count`,
  `unknown_capabilities`), never stored or sent to. From here only a removed
  or changed shape bumps `PROTOCOL_VERSION`; this change bumped it to 3, so it
  rolls out harness first, then an image upgrade (the agent-teammates
  runbook's guest protocol trap). Stored daemon state is unchanged: no
  recreate.

### As built: the browser network (step 8, protocol 4)

- **Commands.** `browser.lease { setting }` and `browser.none {}`
  (`teammate_guest_protocol::browser`), each with its capability, both
  listed by the daemon. The setting is what the old script fetched: the
  proxy and generation, the country, time zone, locale and bypass list,
  the upstream (scheme, host, port, sign-in), and two additions: `probe`
  (Macro's gateway, which the computer once read from its key file) and
  `validForMs`, the lease's validity from receipt. `Debug` shows only the
  upstream's scheme. Outcomes are kinds: `residential`, `fallback
  { fallback }`, `direct`, `malformed`, `failed`.
- **Events.** `GuestEvent::BrowserFallback { fallback }` (reason
  `unreachable`, `probeFailed` or `forwarderExited`, its id, the lease)
  each time the browser falls back, and `GuestEvent::BrowserUsage { runId,
  totalBytes }` every minute while gost runs and as it stops. Events
  queue in the daemon (at most 32) while no socket is up. They are new
  variants, sent only after the harness pushes a lease, so they need no
  version.
- **Protocol 4.** `agent.deliver` lost `browserNetwork`, and `AgentRefusal`
  its two browser network refusals: a removed field, so the old harness's
  deliver no longer decodes (`deny_unknown_fields`) and the version is 4.
  Rollout: the harness first, then an image upgrade, as protocol 3. Stored
  daemon state is unchanged; a stored outcome of a removed refusal is
  skipped, as protocol 2's were.
- **The harness pushes.** The replica holding a guest's socket runs
  `keep_browser_network` (`computers/guest/browser.rs`) for a guest listing
  both capabilities: it asks the pool (`BrowserProxyService::caller_of`,
  then `own_network`, the old GET's renew-or-settle) and pushes the lease
  at once, again every 5 minutes with 10 minutes to run (never past its
  provider's expiry), or `browser.none` once while the agent waits, asking
  every minute. Asking is what keeps the lease and the place in line, as
  the computer's renewals did, so `LEASE_STALE_AFTER` (15 minutes) still
  ends a lost computer's lease, after its guest stopped using it at 10.
  The outcome is the pool's observation (`observed`: residential, or the
  fallback once by its id); a fallback event of `probeFailed` or
  `forwarderExited` is the old `/failed` (`report_failed`: Macro checks
  the proxy and moves the agent off a bad one) and asks again at once;
  usage events feed `ahs.proxy.bytes`. Spans:
  `teammates.guest.browser_lease` (computer, proxy, generation, validity,
  outcome kind), `teammates.guest.browser_fallback`.
- **The daemon runs gost through a unit it configures**
  (`macro-browser-net.service`), not as its own child: the unit keeps gost
  as its own user with no capabilities, `ProtectProc=invisible` and
  `MemoryDenyWriteExecute`, which a child of the root daemon would lose,
  and the daemon needs no new privilege or syscall (it already drives
  units with `systemctl`). `BindsTo=teammate-guest.service` stops gost with
  the daemon, so the proxy never runs past the deadline the daemon
  watches. The daemon writes gost's configuration root-only
  (`/run/macro-browser-net-config`, loaded as a credential), restarts the
  unit, probes the candidate on a staging socket (an HTTP `CONNECT` to the
  gateway through it; 200 passes, where the script fetched a page), moves
  it live and publishes `browser.json` (now root's), which the switcher,
  `agent-browser-check` and `agent-browser` read unchanged.
- **Fallbacks** keep the script's rules: a lease unrenewed past its
  validity (boot time) is `unreachable`/`expired`; a probe that fails on
  a lease or on a renewal is `probeFailed`; gost gone (its socket refuses)
  is `forwarderExited`. gost stops and its configuration goes at once. The
  same fallback of the same lease keeps its id, across a daemon restart
  too (root's snapshot); a proxy that failed is tried again on a renewal
  10 minutes on, an expiry on the next renewal, a new lease at once.
  `agent.remove` stops gost and unpublishes.
- **The unit's sandbox.** The daemon adds only `ReadWritePaths` for gost's
  sockets, its configuration and the published file; unix sockets and
  loopback TCP (gost's metrics) are families it had. A unit test runs a
  lease, a fallback and `none` under a seccomp filter refusing `openat2`
  and every other socket family.
- **Deleted.** `files/agent-browser-net`, `-probe`, the browser network's
  key (`BrowserNetworkKey`, `team_agents.browser_network_key_hash` writes,
  `computer_for_key`), the `/team_agents/me/browser_network` GET, `/renew`
  and `/failed` routes and their types, `MACRO_BROWSER_NETWORK_KEY` and
  `browser-network.env` (`AgentEnrollment::browser_network_key`,
  `deliver_command`'s split, macrod's `browser-network-key` accept), and
  `POST /brain/proxy/usage`. The `browser_network_key_hash` column stays
  until a later migration drops it, so a rolling deploy's old replicas
  can still write it. No Doppler key was used by any of it.
- **Not carried over.** The script's GET backoff and its failure reports
  kept on disk for an hour: the harness asks on its own rhythm, and a
  fallback lost with a socket is still recorded from the next lease's
  outcome (Macro's routine checks cover the proxy). Verified by
  `macro-box-guest` (a lease through a stand-in pool, its sign-in out of
  the agent's reach, a pool that is down, an expiry, `none`, gost stopping
  with the daemon) and `macro-box` (the unit, switcher and browser on each
  published network).

### As built: the final deletions (step 9)

- **`ApplyAgent` is gone.** `ToRuntimeMessage::ApplyAgent`, its
  `AgentEnvironment` and the `apply-agent` accept entry left
  `agent_runtime_protocol`; macrod no longer stages an environment into
  `/run/macro-agent-inbox` (`agent_env.rs`), advertises the message, or
  writes `/var/lib/macrod/runtime-bucket-url` (only the deleted updater read
  it; the daemon writes its own). The boot-path VM test's fake backend no
  longer sends it. A person's macrod is otherwise unchanged.
- **No harness pairing on an agent's computer.** `Enrollment` carries an
  `EnrollmentClaim`, flattened and tagged by `role`: a person's
  `pairing_id` and `device_secret`, as macrod reads them, or an agent's
  `guest_secret`. An agent's enrollment creates its team harness
  (`HarnessService::create_hosted_harness`, the harness row and team grant
  under the computer's lock, no `harness_pairing_requests` row), which
  `harness_id`, the screen and agent bindings still use; a person's keeps
  `create_hosted_pairing`. The pairing routes stay: people's computers and
  paired machines use them. Pairings already issued to agent computers were
  never claimed and expire with every unclaimed pairing.
- **The fleet asks the right claim.** `FleetEnrollment::claimed` takes the
  pairing the fleet recorded, if any: a person's computer asks whether it
  was claimed, an agent's whether its guest claimed this generation
  (`ComputerRepo::guest_claimed`, `hosted_runtime_guest_claim.claimed_at`).
  Before, an agent's never-claimed pairing made every create retry issue a
  new secret, even to a daemon that had claimed. The Firecracker host API's
  `pairingId` is optional (absent on an agent's computer), and the host
  agent's and DockerFleet's enrollment restart restarts
  `teammate-guest.service` on an agent's computer rather than macrod's units.
- **The hello** reads the Home Manager status through `agent_home`'s safe
  open (one `openat` per component, `O_NOFOLLOW`, `O_NONBLOCK`, regular files
  only, 64 bytes), so a FIFO or symlink the agent plants reads as no
  generation. Its `build.commit` is the image's source revision, not the
  package's: the image's system configuration writes the flake's rev (or
  `<rev>-dirty` from a dirty tree) to `/etc/macro/revision`
  (`macro.box.revision`), and the daemon reads it at each hello (`unknown`
  when absent or not a rev). Stamping the package instead would rebuild it,
  and every image, on every commit; `.#macro-box-teammate-guest` stays the
  same across commits that don't touch its sources.
- **Rollout.** No protocol bump and no change to the daemon's stored state:
  no recreate. Host agents first (an older one refuses a create without
  `pairingId`), then the harness, then an image upgrade for the hello and
  macrod. Verified by unit tests, `macro-box-guest` (a FIFO and a symlinked
  status, the image's revision) and `macro-box` (a person's computer has no
  inbox, agent environment or runtime bucket record).
- **Kept.** `/var/lib/macrod` keeps its name on an agent's computer
  (`agent.env`, the runtime bucket origin): it is on the data disk, so a
  rename is a stored-state change. The browser lease, `macro-browser-net`,
  gost and `browser_proxies` wait on a separate decision.

## Related

#13393 (release channels), #13418 (the image upgrade pass in every environment, stage-only upgrades),
#13848 (`follow_newest`), #13197 (one reconciler for teammate provisioning:
the `Agents` area is its operator surface), #12863 (local runtime release),
#13863 (teammate Home Manager).
