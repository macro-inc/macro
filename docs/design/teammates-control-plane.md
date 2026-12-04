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
| Image upgrades | `.github/workflows/firecracker-image-rollout.yml` | CI fetches `macro-db-dev`; dev-only input and guards | upgrade rows | #13418, then the convergence pass |
| Image upgrades | `crates/hosted_runtimes/src/bin/image_upgrade.rs` | CLI with `--database-url-file`, `Environment::Dev` only | upgrade rows | #13418 removes it |
| Image upgrades | `services/agent_harness_service/src/computers.rs` | env switch: the upgrade pass runs only in dev | — | #13418 |
| Runtime update | `.github/workflows/agent-runtime-rollout.yml` | dev-only guards; Doppler download of dev's `INTERNAL_API_KEY` | one computer's update | environment secret; guard dropped |
| Runtime update | `tooling/teammates_admin/src/runtime.rs` | `Environment::Develop` only | — | dropped: one computer's update is allowed anywhere, typed confirmation in prod is the computer id |
| Mail | `tooling/teammates_admin/src/mail.rs` | CLI with `DATABASE_URL` + provider key (email-service Doppler) | mailbox release, orphan delete | `Mail` via email_service |
| Release channels | `teammates_admin channels` | already internal routes; run with `doppler run --config dev` | — | `Runtime::SetDesired` over the default channel, set to all at once |
| Proxies, redeliver | `teammates_admin` `proxies`, `computers` | already internal routes; run with `doppler run --config dev` | — | moved onto `/internal/admin` |
| Rollout gate | `crates/hosted_runtimes/src/outbound/rollout_allowlist.rs` | env switch (`COMPUTERS_ROLLOUT_ALLOWLIST`, refused in prod) | which teams get computers | out of scope here (product rollout, not control plane); noted |
| Image runtime pin | `nix/macro-box/image-runtime.json` | committed file | runtime baked into an image | stays: a build input, not environment state |
| Stale doc | `agent-teammates-prod.md` (`image_upgrades_allowed`) | doc | — | fixed with #13418's follow-up |

Read-only hand SQL in the prod runbook (host, computer and agent counts)
becomes `Hosts::List` and `Computers::Show`. No workflow sets the dev image on
a schedule today; agent provisioning has no hand path (it is #13197's).

## Design

### One endpoint, one algebraic command

agent_harness_service serves `POST /internal/admin`, internal API key only
(`InternalOnly`). The body is an `AdminCommand`; the answer is an
`AdminOutcome`. Both are serde internally tagged (`area`, then `command`),
`camelCase`, `utoipa::ToSchema`, and matched exhaustively on both sides; there
are no string verbs and no per-command routes.

```rust
#[serde(tag = "area", rename_all = "camelCase")]
enum AdminCommand {
    Runtime(RuntimeCommand),    // the desired runtime; one computer's update
    Images(ImageCommand),       // published images, the desired image
    Hosts(HostCommand),         // list, register, admitting, overcommit
    Computers(ComputerCommand), // show, move, retry, redeliver, wake
    Proxies(ProxyCommand),      // import, status, drain
    Mail(MailCommand),          // list, release, delete-orphan
    Agents(AgentCommand),       // reserved for #13197's reconciler
}

#[serde(tag = "command", rename_all = "camelCase")]
enum RuntimeCommand {
    Desired,
    SetDesired { version: Version, expected: Option<Version> },
    Update { computer: ComputerId, bundle: RuntimeBundle, confirm: ComputerId },
    Status { id: Uuid },
}
```

Each area's enum, its outcome and its handler live in the crate that owns the
area (`hosted_runtimes` for runtime, images, hosts and computers; `team_agents` for proxies; `agent_mailbox` for mail).
A small new crate, `teammates_control`, holds only the root `AdminCommand` /
`AdminOutcome`, the `AdminArea` trait each area's admin service implements
(`fn run(&self, command) -> impl Future<Output = Result<Outcome, AdminError>>`),
and the inbound router; agent_harness_service composes it. The CLI depends on
the command types (serde + clap derives behind a `cli` feature), never on an
adapter.

Rules every command keeps:

- **Compare-and-set.** Every write names the state it was decided from:
  the desired version it replaces, a host's settings as read. A write whose guard no longer
  holds is answered `AdminOutcome::Conflict { current }` and changes nothing;
  the CLI shows `current` and stops. Reads never need one.
- **Typed confirmation.** A destructive command (one computer's update, a
  drain, a mail release) carries
  `Confirm<Id>`: the exact id the operator typed. The handler compares it with
  the command's own id, so a script cannot skip it by accident; `--yes` in the
  CLI fills it from the argument.
- **One environment.** The handler acts on its own environment. Nothing in a
  command names one, and nothing branches on `Environment`: what differs
  between dev and prod is data (the desired runtime and image, host rows).
- **No content out.** Outcomes carry ids, versions, states, times and counts;
  never a presigned URL, a credential, mail or a prompt.
- **Mail stays in email_service.** It holds the mail provider key and
  `agent_mailbox`. The harness forwards `AdminCommand::Mail` to email_service's
  internal `POST /internal/admin/mail` (the same `MailCommand` type), so the
  operator still sees one endpoint and the harness never holds the provider
  key. `teammates_admin`'s `mail` feature and its `DATABASE_URL` go away.

### The CLI is a thin client

`teammates_admin` keeps its subcommands, but each clap variant converts
straight into an `AdminCommand` (`impl From<cli::Runtime> for RuntimeCommand`,
tested), the CLI reads the guard it needs with a `Show` first, asks for the
typed confirmation, sends one request and prints the outcome. It reads only
`ENVIRONMENT` (to pick `AgentHarnessServiceUrl`) and `INTERNAL_API_KEY`. No
`DATABASE_URL`, provider key or AWS credential; it builds musl-static with no
features.

### Desired state: one runtime and one image, every computer at once

For now there is no rollout: no batches, no candidate or promotion, no pause
state machine. Each environment has one desired runtime and one desired
image, and the harness converges every computer onto them.

| Desired state | Stored in | Converged by |
| --- | --- | --- |
| The runtime | the default release channel's target, set all at once (batches `[100]`, `follow_newest` on, no pause on rollback) | the release rollout pass (exists): every computer off the target is due at once, four in flight at a time (`MAX_IN_FLIGHT`, a load cap on the hosts, not a rollout stage) |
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
a version the release catalog lacks or of another major. The channel
machinery from #13393 stays only as that storage: its candidate, promotion,
batches, pause and per-computer pins are unused, and a follow-up deletes them
(and `teammates_admin channels`). Image versions are data in Postgres, never
Doppler: the image a new computer boots is `desired_image`, so moving dev and
later prod is the same command against two harnesses.

### CI

Workflows build and publish artifacts (bundles to S3, image files to S3),
then call `teammates_admin` against the target environment's harness with that
environment's internal key, fetched from a GitHub environment secret, not a
Doppler download:

- Teammate runtime release: publishes the bundle; `follow_newest` on the
  default channel makes it desired (#13848), or `runtime set-desired`.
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
(`ok`, `conflict`, `refused`, `error`) and the caller's trace parent, so a CI
run's trace continues into the harness. Each reconciler round is its own span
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
4. `Computers` (move, retry, redeliver, wake, clear a hold) and `Proxies`
   onto the endpoint; the old `/internal/*` operator routes go.
5. `Mail` behind email_service's internal route; the CLI's `mail` feature and
   `DATABASE_URL` go.
6. `image_release`, `desired_image`, `Images` commands and the image
   convergence pass (on #13418's upgrade machinery, without its computer
   lists); `COMPUTERS_IMAGE` / `COMPUTERS_AGENT_IMAGE` leave Doppler.
7. Workflows: environment secrets for the internal key, no Doppler download,
   no `== dev` guards.
8. Delete the unused channel machinery (candidate, promotion, batches, pause,
   pins) and `teammates_admin channels`.

## Related

#13393 (release channels), #13418 (image upgrades through harness routes),
#13848 (`follow_newest`), #13197 (one reconciler for teammate provisioning:
the `Agents` area is its operator surface), #12863 (local runtime release).
