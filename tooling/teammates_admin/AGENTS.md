# teammates_admin

The operator CLI for agent teammates: `teammates_admin --env <local|dev|prod>
<area> <verb>` (no default environment), areas `status`, `agents`, `hosts`,
`computers`, `proxies`, `runtime` (all via `src/control_plane.rs`: `POST
/internal/admin`, `TEAMMATES_OPERATOR_KEY`, CI's `GITHUB_RUN_ID` as actor),
`mail` and `channels`. Tables by default, `--json` for scripts; exit codes are
`cli::Exit`. Feature `mail` (default) links Kafka's C library; without it the
binary builds musl-static (the rollout workflow's).
## Recipes

- A new subcommand's use case lives in the owning domain crate behind its
  ports, tested there (like `agent_mailbox::domain::admin`); this binary has no
  SQL, raw provider calls or policy. Add `src/<area>.rs` and a `main.rs` variant.
- `mail` runs under `email-service`; every other area under
  `agent-harness-service` through the harness, which holds the grants,
  catalog and bucket:

  ```bash
  doppler run --project email-service --config dev -- \
    cargo run -p teammates_admin -- --env dev mail list
  doppler run --project agent-harness-service --config dev -- \
    cargo run -p teammates_admin -- --env dev channels list
  ```

- `mail release` refuses a seated agent; `delete-orphan` deletes only a mailbox
  `list` marks `orphan`. `computers redeliver` re-hands a running teammate its
  environment ([runbook](../../docs/runbooks/firecracker-computers.md)).
- Commands that change what computers run ask for the typed channel name or
  computer id; the harness refuses an `edit` from stale settings.
  `runtime set-desired <version|newest>` sends the desired version it read
  (`--expected`) and is refused if it changed; `runtime update`'s
  `{version, digest, url}` request file is read and never printed
  ([rollout](../../docs/runbooks/firecracker-computers-rollout.md)).

## Checks

`cargo test -p teammates_admin`; use cases are tested in `agent_mailbox`,
`team_agents` (both `--all-features`) and `hosted_runtimes`.

## Gotchas

- One environment per run, from its own Doppler config; never accept a second
  environment's credentials. Running against prod needs explicit permission.
- Print ids, times and counts only: never mail, prompts, secrets or content.
- A destructive command refuses anything this environment doesn't own and
  proceeds only after `confirm::typed` with the exact id.
- Read only the config an area needs, so one missing secret never blocks
  another area.
