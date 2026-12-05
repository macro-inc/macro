# teammates_admin

The one operator CLI for agent teammates: `mail`, `proxies`, `hosts`, `computers`,
`channels` (release channels), `runtime` (the desired runtime, one
computer's update) and `images`. `mail`, `hosts`, `runtime` and `images` go through `src/control_plane.rs`
(`POST /internal/admin`, `TEAMMATES_OPERATOR_KEY`, `GITHUB_RUN_ID`); the
harness forwards `mail` to email_service. `guest serve` is the root guest
daemon on an agent computer (`guest/transaction` runs runtime updates, keeping
outcomes until acked). Default feature `operator` is all but `guest`, built
musl-static for rollouts; the computer image builds `--no-default-features`,
free of sqlx, axum and AWS (outside workspace-hack). Add provisioning and
removal under `agents`.

## Recipes

- A new subcommand's use case lives in the owning domain crate behind its
  ports, tested there (like `agent_mailbox::domain::admin`); this binary has no
  SQL, raw provider calls or policy. Add `src/<area>.rs` and a `main.rs` variant.
- Every area but `runtime publish` runs under `agent-harness-service`:

  ```bash
  doppler run --project agent-harness-service --config dev -- \
    env ENVIRONMENT=dev cargo run -p teammates_admin -- mail list
  ```

- `mail release` refuses a seated agent; `delete-orphan` only a mailbox `list`
  marks `orphan` (email_service checks the typed id). `computers redeliver`
  re-hands a running teammate its environment ([runbook](../../docs/runbooks/firecracker-computers.md)).
- Commands that change what computers run ask for the typed channel name or
  computer id; `runtime set-desired` sends `--expected` and is refused if it
  changed; `runtime update`'s request file is never printed
  ([rollout](../../docs/runbooks/firecracker-computers-rollout.md)).
- `runtime publish` (feature `release`, the only one linking the AWS SDK) is
  the release workflow's: CI's bucket key and `GH_TOKEN`, no control plane.

## Checks

`cargo test -p teammates_admin` (also `--no-default-features`, updater double
`src/guest/test-runtime-update`, and `--features release`); use cases are
tested in `agent_mailbox`, `team_agents` (`--all-features`), `hosted_runtimes`.

## Gotchas

- One environment per run, from its Doppler config; prod needs permission.
- Print ids, times and counts only: never mail, prompts, secrets, guest frames
  or content.
- A destructive command refuses anything this environment doesn't own and
  proceeds only after `confirm::typed` with the exact id.
- Read only the config an area needs: one missing secret never blocks another.
