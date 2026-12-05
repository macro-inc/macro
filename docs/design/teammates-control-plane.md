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
| Image upgrades | `crates/hosted_runtimes/src/bin/image_upgrade.rs` | CLI with `--database-url-file`, `Environment::Dev` only | upgrade rows | goes with the `Images` commands |
| Image upgrades | `services/agent_harness_service/src/computers.rs` | env switch: the upgrade pass runs only in dev | — | #13418 (fixed) |
| Runtime update | `.github/workflows/agent-runtime-rollout.yml` | dev-only guards; Doppler download of dev's `INTERNAL_API_KEY` | one computer's update | environment secret; guard dropped |
| Runtime update | `tooling/teammates_admin/src/runtime.rs` | `Environment::Develop` only | — | dropped: one computer's update is allowed anywhere, typed confirmation in prod is the computer id |
| Mail | `tooling/teammates_admin/src/mail.rs` | CLI with `DATABASE_URL` + provider key (email-service Doppler) | mailbox release, orphan delete | `Mail` via email_service |
| Release channels | `teammates_admin channels` | already internal routes; run with `doppler run --config dev` | — | `Runtime::SetDesired` over the default channel, set to all at once |
| Proxies, redeliver | `teammates_admin` `proxies`, `computers` | already internal routes; run with `doppler run --config dev` | — | moved onto `/internal/admin` |
| Rollout gate | `crates/hosted_runtimes/src/outbound/rollout_allowlist.rs` | env switch (`COMPUTERS_ROLLOUT_ALLOWLIST`, refused in prod) | which teams get computers | out of scope here (product rollout, not control plane); noted |
| Image runtime pin | `nix/macro-box/image-runtime.json` | committed file | runtime baked into an image | stays: a build input, not environment state |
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
`teammates_admin_audit` row (actor, command, target, outcome, time). Prod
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
  internal `POST /internal/admin/mail` (the same `MailCommand` type) at
  `EmailServiceUrl`, injecting trace headers, so the operator still sees one
  endpoint and the harness never holds the provider key. `teammates_admin`'s
  `mail` feature and its `DATABASE_URL` go away. `mail list` keeps reporting
  other environments' mailboxes on the shared provider account as
  `other-env`, read-only: it changes only its own.
- **Service-to-service routes stay.** `/internal/computers/agents/{user_id}/wake`
  (`computer_wake_client`, called by email_service and agent_mailbox) is not an
  operator route and keeps its path and the internal key. Only the operator
  routes `teammates_admin` calls today move onto `/internal/admin`:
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

- Teammate runtime release: `teammates_admin runtime publish` publishes the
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
`crates/hosted_runtimes/AGENTS.md` and the runbooks whose hand SQL it removes.

## Related

#13393 (release channels), #13418 (the image upgrade pass in every environment, stage-only upgrades),
#13848 (`follow_newest`), #13197 (one reconciler for teammate provisioning:
the `Agents` area is its operator surface), #12863 (local runtime release).
