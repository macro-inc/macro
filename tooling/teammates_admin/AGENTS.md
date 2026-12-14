# teammates_admin

The operator CLI for agent teammates: `teammates_admin --env <local|dev|prod> <area> <verb>` (no
default environment), areas `status`, `agents`, `hosts`, `computers`, `proxies`, `runtime`, `images`, `mail`
(all via `src/control_plane.rs`: `POST /internal/admin`, `TEAMMATES_OPERATOR_KEY`, CI's
`GITHUB_RUN_ID` as actor; the harness forwards `mail` to email_service), `channels`, and
`brain-migrations`. Print tables or one newline-terminated document on stdout with `--json`.
Prompts and diagnostics go to stderr. Exit codes are `cli::Exit`.

`guest serve` is the root guest daemon on an agent computer: it installs and updates the runtime
(`guest/transaction`), delivers the agent, serves `guest/agent_home`, keeping outcomes till acked. Default feature `operator` is all but `guest`, built musl-static for rollouts;
the computer image builds `--no-default-features`, free of sqlx, axum, AWS (outside
workspace-hack).

## Recipes

- A new subcommand's use case lives in the owning domain crate behind its ports, tested there (like
  `agent_mailbox_core::admin`); this binary has no SQL, raw provider calls or policy. Add
  `src/<area>.rs` and a `main.rs` variant.
- Harness commands use `agent-harness-service`'s Doppler config. Each command's use and refusals:
  [operator guide](../../docs/runbooks/teammates-admin.md).
- `brain-migrations` reads the agent git index with the selected environment's internal API key file.
- `--env prod runtime publish` (feature `release`, the only one linking the AWS SDK) uses the
  release workflow's AWS credentials and `GH_TOKEN` against the shared release catalog. It verifies
  `NIX_CACHE_URL` matches the catalog and plans unless given `--bundle`. The publish step uses `--yes`.

## Checks

`just rust-test -p teammates_admin` (and `--no-default-features` for the guest daemon, and
`--features release`); use cases are tested in `agent_mailbox`, `team_agents` (both
`--all-features`) and `hosted_runtimes`.

## Gotchas

- One environment per run, from its own Doppler config; never accept a second environment's
  credentials. Running against prod needs explicit permission.
- Print ids, times, counts and brain migration decision metadata. Never print mail, prompts, secrets, guest frames or raw brain files.
- Operator HTTP clients select the built-in endpoints for that environment. Credentials come
  from the matching scoped config and do not select the target.
- A mutation proceeds only after `confirm::confirmed` with the exact target or `--yes`. Confirmation
  needs a terminal on stdin and stderr. Refusal or EOF exits 10. Commands with `--dry-run` can
  preview without confirmation.
- Read only the config an area needs, so one missing secret never blocks another area.
