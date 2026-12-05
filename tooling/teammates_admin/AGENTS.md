# teammates_admin

The one operator CLI for agent teammates: `mail` (agent mailboxes), `proxies`
(residential browser proxies), `computers` (Firecracker computers), `channels`
(teammate runtime release channels) and `runtime` (the desired runtime, and one
computer's update, via `src/control_plane.rs`: `POST /internal/admin`,
`TEAMMATES_OPERATOR_KEY`, CI's `GITHUB_RUN_ID` as actor), and `runtime publish`
(feature `release`). Add provisioning and
removal under `agents`. Feature `mail` (default) links Kafka's C library;
without it the binary builds musl-static (the runtime rollout workflow's).

## Recipes

- A new subcommand's use case lives in the owning domain crate behind its
  ports, tested there (like `agent_mailbox::domain::admin`); this binary has no
  SQL, raw provider calls or policy. Add `src/<area>.rs` and a `main.rs` variant.
- `mail` runs under `email-service`; every other area but `runtime publish` under
  `agent-harness-service` (which lacks `ENVIRONMENT`) through the harness's
  internal routes, since the harness holds the grants, catalog and bucket:

  ```bash
  doppler run --project email-service --config dev -- \
    cargo run -p teammates_admin -- mail list
  doppler run --project agent-harness-service --config dev -- \
    env ENVIRONMENT=dev cargo run -p teammates_admin -- channels list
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
- `runtime publish` is the one command with no control plane: it is for the
  release workflow, with CI's bucket key (`NIX_CACHE_URL`, AWS credentials,
  `GH_TOKEN` for `main`'s history) to release the runtime it built; the use
  case is `hosted_runtimes::domain::runtime_publish`. Without `--bundle` it
  only plans (`build=true|false` in `GITHUB_OUTPUT`).
- Only feature `release` (off by default) links the AWS SDK, for `runtime
  publish`; the rollout workflows' static build and every default build hold
  no AWS. Never enable it anywhere but the release workflow.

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
