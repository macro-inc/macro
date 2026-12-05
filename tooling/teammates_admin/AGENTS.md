# teammates_admin

The operator CLI for agent teammates: `teammates_admin --env <local|dev|prod> <area> <verb>` (no
default environment), areas `status`, `agents`, `hosts`, `computers`, `proxies`, `runtime`, `mail`
(all via `src/control_plane.rs`: `POST /internal/admin`, `TEAMMATES_OPERATOR_KEY`, CI's
`GITHUB_RUN_ID` as actor; the harness forwards `mail` to email_service) and `channels`. Tables by
default, `--json` for scripts; exit codes are `cli::Exit`. `guest serve` (no `--env`) is the root
guest daemon on an agent computer (no macrod): it installs and updates the runtime
(`guest/transaction`), delivers the agent, and keeps the screen's drive files, the clipboard check
and the Home Manager rebuild (`guest/agent_home`, which opens the agent's home through no symlink),
keeping outcomes until acked. Default feature `operator` is all but `guest`, built musl-static for rollouts;
the computer image builds `--no-default-features`, free of sqlx, axum and AWS (outside
workspace-hack).

## Recipes

- A new subcommand's use case lives in the owning domain crate behind its ports, tested there (like
  `agent_mailbox::domain::admin`); this binary has no SQL, raw provider calls or policy. Add
  `src/<area>.rs` and a `main.rs` variant.
- Every area but `runtime publish` runs under `agent-harness-service`'s Doppler config, through the
  harness, which holds the grants, catalog and bucket. How to run and use each area:
  [operator guide](../../docs/runbooks/teammates-admin.md).

- `mail release` refuses a seated agent; `delete-orphan` only a mailbox `list` marks `orphan`
  (email_service checks the typed id). `agents create` is the owner's Members invite, sent as them;
  `computers redeliver` re-hands a running teammate its environment ([runbook](../../docs/runbooks/firecracker-computers.md)).
- Commands that change what computers run ask for the typed channel name or computer id; the harness
  refuses an `edit` from stale settings. `runtime set-desired <version|newest>` sends the desired
  version it read (`--expected`) and is refused if it changed; `runtime update`'s `{version, digest,
  url}` request file is read and never printed; `runtime abandon` ends only an unstarted update
  ([rollout](../../docs/runbooks/firecracker-computers-rollout.md)).
- `runtime publish` (feature `release`, the only one linking the AWS SDK; no `--env`) is the release
  workflow's: CI's bucket key and `GH_TOKEN`, no control plane.

## Checks

`cargo test -p teammates_admin` (and `--no-default-features` for the guest daemon, and
`--features release`); use cases are tested in `agent_mailbox`, `team_agents` (both
`--all-features`) and `hosted_runtimes`.

## Gotchas

- One environment per run, from its own Doppler config; never accept a second environment's
  credentials. Running against prod needs explicit permission.
- Print ids, times and counts only: never mail, prompts, secrets, guest frames or content.
- A destructive command refuses anything this environment doesn't own and proceeds only after
  `confirm::typed` with the exact id.
- Read only the config an area needs, so one missing secret never blocks another area.
