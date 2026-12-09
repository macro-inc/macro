# teammates_admin: the operator guide

`teammates_admin` is the one operator CLI for agent teammates. Most areas
send one typed command to the harness's control plane
(`POST /internal/admin`), which records it in an append-only audit log before
it runs ([design](../design/teammates-control-plane.md)). This guide shows each
area with one real example, taken read-only or as a dry run on dev on
2026-12-05 (images on 2026-12-06). Ids are dev's; owner emails are left out.

Code and conventions: [`tooling/teammates_admin`](../../tooling/teammates_admin/AGENTS.md).

## Running it

Build it once and run it under the harness's Doppler config for the
environment you name. The config holds `TEAMMATES_OPERATOR_KEY`. Never print it.

```sh
cargo build -p teammates_admin
export PATH="$PWD/target/debug:$PATH"
doppler run --project agent-harness-service --config dev -- teammates_admin --env dev status
```

Use the same Doppler prefix for the control-plane examples below.

- Put `--env local|dev|prod` before the subcommand. Use
  the matching config (`dev` or `prd`). The CLI uses the built-in service
  endpoints for the selected environment and ignores ambient service URL overrides.
- **Prod needs explicit approval** for anything that changes state. Its reads
  are safe but still go through the prod config, so ask before you load it.
- Results go to stdout. Add `--json` for a single newline-terminated JSON document.
  Prompts, progress and errors go to stderr.
- A write asks you to type its target. Both stdin and stderr must be terminals.
  For automation, pass `--yes`. Where a command offers `--dry-run`, it previews
  without confirmation.
- Exit codes (`cli::Exit`):

  | Code | Meaning |
  | --- | --- |
  | 0 | done |
  | 1 | failed for another reason |
  | 2 | usage |
  | 3 | invalid |
  | 4 | not found |
  | 5 | changed since you read it: read again |
  | 6 | refused |
  | 7 | key not accepted |
  | 8 | a service it needs is down |
  | 9 | area not built yet |
  | 10 | not confirmed |
  | 11 | something holds it for now (a runtime update holds the computer): retry shortly |

## Brain migrations

These commands read the agent git index. Use a file holding the internal API
key for the selected environment.

```sh
teammates_admin --env dev brain-migrations status 'macro|agent@example.com' --internal-api-key-file /path/to/key
teammates_admin --env dev brain-migrations unanswered 12 --internal-api-key-file /path/to/key
```

`status` prints the migration number, decision, time, decision maker and reason. `unanswered`
prints one ID per line. Add `--json` for an array of results.

## Areas

### status

```console
$ teammates_admin --env dev status
RUNTIME
desired runtime 4.0.31, following the newest 4.x (since 2026-12-05 13:19:11.858553 UTC)

HOSTS
NAME            ID                                    ADMITTING  VCPUS  MEMORY_MIB  RESIDENT_MIB  REPORTED                        AWAKE  SOLD  COMPUTERS
runtime-dev-1   01a1d22a-88e8-72c2-b054-7b8466cdccb0  false      -      -           -             -                               3      9     0
microvm-demo-1  01a1f05f-1a2c-7cbf-b128-da45a0606093  true       32     128000      31086         2026-12-05 15:12:09.476179 UTC  45     90    4

PROXIES
usable 5 (leased 2, free 3), bad 0, lapsed 0, waiting 0 (0 asking)
```

Failed sections are marked unavailable in the result. The CLI explains why
on stderr and exits 8.

### agents

`list` (`--team <id>` or `--owner <email or user id>`), `show`, `create`,
`remove` and `restart`. An agent is named by its computer id or its user id.
The `AGENT` column is the agent's telemetry id, never its email.

```console
$ teammates_admin --env dev agents show 01a246a9-2b6a-73e0-934b-4dd0ef66f7c8
AGENT                                                             TEAM                                  COMPUTER                              STATUS   CREATED                         FIRST_ONLINE
0b2a015710fbaeaff4edf9232ad812823c9ac8463c2f61aa156cea26c480502a  019a2655-62e5-7e3d-9c94-774b3dde6c0a  01a246a9-2b6a-73e0-934b-4dd0ef66f7c8  Running  2026-12-05 14:43:41.216149 UTC  2026-12-05 14:44:00.567342 UTC

FIELD            VALUE
mailbox          Ready
browser          residential
generation       -
computer status  Ready
host             01a1f05f-1a2c-7cbf-b128-da45a0606093
image            macro-box-agent/2026-12-05x
runtime          4.0.31
hibernated       false
```

To remove or create one on someone's behalf, see
[below](#remove-or-recreate-a-teammate-on-someones-behalf).

### computers

`list`, `show`, `moves`, `move`, `retry`, `redeliver` and `wake`. `list`
finds computers newest first, narrowed by `--team`, `--host`, `--agent
macro|<agent email>` and `--hibernated true|false` (at most `--limit`, 100);
`show` adds the first setup's milestones. Moves and redelivery
are covered in the
[Firecracker computers runbook](firecracker-computers.md), and a retry in the
[production runbook](agent-teammates-prod.md#6-smoke-test).

```console
$ teammates_admin --env dev computers show 01a246a9-2b6a-73e0-934b-4dd0ef66f7c8
computer 01a246a9-2b6a-73e0-934b-4dd0ef66f7c8 of team 019a2655-62e5-7e3d-9c94-774b3dde6c0a: Ready on host 01a1f05f-1a2c-7cbf-b128-da45a0606093, image macro-box-agent/2026-12-05x, runtime 4.0.31, generation 1
  setup: reserved 2026-12-05 18:02:11 UTC
  provisioned: 2026-12-05 18:02:11 UTC
  booting: 2026-12-05 18:02:12 UTC
  connected: 2026-12-05 18:02:16 UTC
  agent delivered: 2026-12-05 18:02:16 UTC
  agent online: 2026-12-05 18:02:21 UTC
```

### runtime and channels

`runtime desired`, `set-desired <version|newest>`, `update` (one computer, to
try a build), `status <update id>`, `abandon <update id> --reason
<recreate|other>` (end an update its guest never started, so it stops holding
its computer) and `clear-hold <update id>` (clear the hold of one that ended
`needs_operator`, once its computer is settled by hand). `channels` manages release channels:
`list`, `show`, `create`, `edit`, `set-candidate`, `set-target`, `promote`,
`pause`, `resume` and `pin`. Both are covered in the
[rollout runbook](firecracker-computers-rollout.md).

- Channel writes ask for the channel name or computer ID. Runtime writes ask
  for the computer ID, update ID or target version.
- `set-desired` sends the desired version it read (or `--expected`) and is
  refused if it changed since; a channel `edit` made from stale settings is
  refused the same way.
- `update` reads its `{version, digest, url}` request file and keeps its contents
  private. With `--wait`, it prints the final outcome of an accepted update
  or the immediate refusal if the update was rejected.
- `--env prod runtime publish` is available with the `release` feature. It
  plans a release to the shared catalog. Publishing requires `--bundle` and
  confirmation. The release workflow passes `--yes` for that step.

```console
$ teammates_admin --env dev runtime desired
desired runtime 5.0.0, following the newest 5.x (since 2026-12-06 05:53:31.725459 UTC)
$ teammates_admin --env dev channels list
dev (major 3): target 3.0.165, candidate none; batches 100%, pause on rollback
dev4 (major 4): target 4.0.66, candidate none; batches 100%, pause on rollback, follows the newest release
dev5 (major 5): target 5.0.0, candidate none; batches 100%, pause on rollback, default, follows the newest release
```

### images

`status`, `releases`, `publish`, `wait-staged` and `set-desired`. An image is published once
its files are uploaded, then made desired for a family of computers (`regular`
or `agent`). The image rollout workflow does both today
([rollout runbook](firecracker-computers-rollout.md)); `agents show` and
`computers show` give the image each computer runs.

```console
$ teammates_admin --env dev images status
FAMILY   DESIRED                      CONVERGED  DRIFTED  SET BY  SET AT
regular  macro-box-agent/2026-12-06c  2          0        <name>  2026-12-06 04:30:14.754183 UTC
agent    macro-box-agent/2026-12-06c  3          0        <name>  2026-12-06 04:30:14.065709 UTC
no upgrade under way
$ teammates_admin --env dev images releases
VERSION                      SOURCE                                    STAGED  PUBLISHED BY  PUBLISHED AT
macro-box-agent/2026-12-06c  f159a90dcef1cbd7222d700cb379a63e46c0f004  yes     <name>        2026-12-06 03:54:56.040805 UTC
$ teammates_admin --env dev images wait-staged macro-box-agent/2026-12-06c --timeout-minutes 1
VERSION                      SOURCE                                    STAGED  PUBLISHED BY  PUBLISHED AT
macro-box-agent/2026-12-06c  f159a90dcef1cbd7222d700cb379a63e46c0f004  yes     <name>        2026-12-06 03:54:56.040805 UTC
```

- `status` lists each family's desired image with how many of its computers
  run it (`CONVERGED`) and how many don't (`DRIFTED`), and the upgrade under
  way.
- `releases` lists the newest published images, and whether each is staged
  on every admitting host (`STAGED`).
- `publish --version <image>/<date><letter> --manifest files.json --by <you>`
  publishes an uploaded image, e.g. `macro-box-agent/2026-12-06c`. `files.json` is the image workflow's
  manifest, `{source_sha, files}`, at
  `s3://macro-nix-cache/firecracker-images/<version>/files.json`. `--by` takes
  your name or the workflow run's URL.
- `wait-staged <version>` waits until a published image is staged on every
  admitting host (an image upgrade has staged its files and goldens), so it
  may be set desired, then prints its release. It only reads, polling
  `releases`, so it fails as unpublished for an image older than that list's
  newest few. It also fails when the wait runs out (`--timeout-minutes`, 180 by
  default).
- `set-desired <regular|agent> <version> --by <you>` makes a published image
  the family's desired one; the harness's convergence pass then upgrades its
  computers (`status` counts them as drifted until it does). It asks for the
  version typed again (`--yes` skips that). It reads the current desired image
  and is refused if that changed before the write; `--expected <version|unset>`
  names the one you read yourself (`unset` when the family has none yet).

### hosts

`list`, `show`, `register` and `edit`. Overcommit settings are explained in
[computer overcommit](computer-overcommit.md).

```console
$ teammates_admin --env dev hosts edit microvm-demo-1 --max-concurrent-starts 4 --dry-run
dry run: nothing changed; the host would be
NAME            ID                                    ADMITTING  VCPUS  MEMORY_MIB  RESIDENT_MIB  REPORTED                        AWAKE  SOLD  COMPUTERS
microvm-demo-1  01a1f05f-1a2c-7cbf-b128-da45a0606093  true       32     128000      31086         2026-12-05 15:12:49.479553 UTC  45     90    4
SETTING                       VALUE
admitting                     true
maxConcurrentStarts           4
...
```

An edit is refused (exit 5) if the host's settings changed since `edit` read
them.

### proxies

`status`, `import` (one `host:port:username:password` per line, `--country`
as an ISO code such as `US`) and `drain`.

```console
$ teammates_admin --env dev proxies status
usable 5 (leased 2, free 3), bad 0, lapsed 0, waiting 0 (0 asking)
$ teammates_admin --env dev proxies import --country US proxies.txt --dry-run
dry run: the list holds 1 proxies; nothing imported
```

The list holds passwords: keep the file `0600` and delete it after the import.

### mail

`list`, `release <agent user id>` and `delete-orphan <mailbox id>`. The harness
forwards these to email_service, which holds the provider key.

```console
$ teammates_admin --env dev mail list
environment: dev
faa96c66-3ff2-45bb-a59b-b398f76f7108  this-env   macro|<email>  created=2026-12-05T14:43:45.291059+00:00  messages=0  newest=none
bb43efb7-9f5f-43a3-b60b-526ed026d3f7  other-env  (local)  created=2026-12-03T20:04:34.320189+00:00  messages=7  newest=2026-12-05T13:58:40.507601+00:00
34f41eac-cb60-4488-a240-8299a17f3170  this-env   macro|<email>  created=2026-12-05T14:43:41.395687+00:00  messages=0  newest=none
total 3: this-env 2, other-env 1, orphan 0, recording 0, untagged 0
```

The provider account is shared by every environment, so `list` shows all of
its mailboxes: whose each is (`this-env` with the agent's user id,
`other-env` with that environment's name, `orphan`, `recording` or
`untagged`), when it was made, its message count and its newest mail. Mail
for another environment's mailbox reaches this environment's webhook too, and
is dropped as `unknown_mailbox`.

- The agent's user id contains an email, so don't paste the listing where
  emails don't belong.
- `release` deletes a removed agent's mailbox, and refuses one an agent still
  holds.
- `delete-orphan` deletes only a mailbox that `list` marks `orphan`;
  email_service checks the id you typed.

## Remove or recreate a teammate on someone's behalf

**Needs approval on prod.** Both run exactly what Members does, through the
same service path, and both are audited with a reason.

**Remove.** Removing releases the computer, keys, connections, mailbox and
repository, then the membership and the seat. The account stays deactivated.

```sh
teammates_admin --env dev agents list --owner <their email>
teammates_admin --env dev agents show <computer id>
teammates_admin --env dev agents remove <computer id> \
  --reason <seat-ended|misbehaving|recreate|other> --dry-run
teammates_admin --env dev agents remove <computer id> \
  --reason <seat-ended|misbehaving|recreate|other>
```

```console
$ teammates_admin --env dev agents remove 01a246a9-3a97-73b1-b5c5-796653fb3b02 --reason other --dry-run
dry run: nothing changed; removing would release agent a7014d28…: computer 01a246a9-3a97-73b1-b5c5-796653fb3b02, keys, connections, mailbox, repository, membership and seat
```

- `remove` asks you to type the id again.
- It is refused (exit 5) if the teammate's status or computer changed since
  `show`: read it again.
- It exits 11 (`busy`) while a runtime update or its recovery holds the
  computer. Nothing was removed; run it again in a few minutes.
- Running it again finishes a removal that stopped part way.
- A runtime update still pending on the computer holds its release, and the
  removal fails until the update ends. If `runtime status <update id>` shows
  it pending on a guest that never started it, `runtime abandon <update id>
  --reason recreate` ends it ([rollout runbook](firecracker-computers-rollout.md)).

**Recreate.** The harness sends the owner's own Members invite as the owner.
The teammate joins their team as theirs, and its computer is bought on their
plan. The owner must be an admin or owner of the team.

```sh
teammates_admin --env dev agents create --owner <their email> --name <name> \
  [--team <team id>] [--job <job description>] --reason <recreate|other> --dry-run
teammates_admin --env dev agents create --owner <their email> --name <name> \
  [--team <team id>] [--job <job description>] --reason <recreate|other>
```

```console
$ teammates_admin --env dev agents create --owner <their email> --name Example --reason other --dry-run
dry run: nothing changed; creating would invite "Example" into team 019a2655-62e5-7e3d-9c94-774b3dde6c0a as the owner's (purchase key operator-01a246c3…)
```

- `create` asks for the owner's user id (`macro|<email>`) typed again.
- It prints the purchase key before sending. After a timeout, rerun with
  `--purchase-key <key>` to retry without buying a second computer.
- The dry run checks the name, the owner's team and role, and `--team`. Only
  the real invite checks the rollout flag and the plan.
- A `no room` conflict (exit 5) created nothing.
- The new teammate's computer id is in the output. Follow it with `agents show`.

## Read the audit

Every command, read or write, leaves a `requested` row: its time, actor
(`operator` or `githubRun` with the run id), area, command, target, reason and
`dry_run`. A `finished` row with the same `command_id` follows, holding the
outcome (`ok` or the error kind). A command whose `requested` row can't be
written doesn't run.

The rows are in MacroDB's `teammates_admin_audit`. Read them in a read-only
transaction, with `DATABASE_URL` from the same Doppler config:

```sh
doppler run --project agent-harness-service --config dev -- bash -c \
  'PGOPTIONS="-c default_transaction_read_only=on" psql "$DATABASE_URL" -X' <<'SQL'
SELECT r.at, r.actor, r.area, r.command, r.target, r.reason, r.dry_run, f.outcome
FROM teammates_admin_audit r
LEFT JOIN teammates_admin_audit f ON f.command_id = r.command_id AND f.phase = 'finished'
WHERE r.phase = 'requested' AND r.at > now() - interval '1 day'
ORDER BY r.at DESC
LIMIT 20;
SQL
```

```console
              at               |  actor   |  area   | command |                target                | reason | dry_run | outcome
-------------------------------+----------+---------+---------+--------------------------------------+--------+---------+----------
 2026-12-05 15:12:55.470266+00 | operator | agents  | remove  | 01a246a9-3a97-73b1-b5c5-796653fb3b02 | other  |         | ok
 2026-12-05 15:12:54.922846+00 | operator | agents  | create  |                                      | other  |         | ok
 2026-12-05 15:12:53.862349+00 | operator | hosts   | edit    | microvm-demo-1                       |        |         | ok
 2026-12-05 15:12:32.977268+00 | operator | mail    | list    |                                      |        |         | upstream
```

- `dry_run` is null on rows written before #14160 was deployed. After that,
  it is `true` or `false` on every `requested` row.
- An agent command's target is its computer id, or its team id for `list
  --team` and `create --team`. It is empty when the command names a person,
  because a user id carries an email.
- The same command's `teammates.admin` span (`env:dev`, `@command_id:<id>`)
  carries the same fields and the error's cause.
