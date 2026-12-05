# teammates_admin

The one operator CLI for agent teammates: `mail` (agent mailboxes), `proxies`
(residential browser proxies), `computers` (Firecracker computers), `channels`
(runtime release channels) and `runtime` (the desired runtime, one computer's
update, via `src/control_plane.rs`: `POST /internal/admin`,
`TEAMMATES_OPERATOR_KEY`, `GITHUB_RUN_ID`). `guest serve` is the root guest
daemon on an agent computer; its runtime commands run the update transaction in
Rust (`guest/transaction`, on the script's files and lock until the
cut-over) and keep outcomes until acked. Add provisioning and
removal under `agents`. Default features: `operator` (all but `guest`) and
`mail` (Kafka's C library). The rollout workflow builds `--no-default-features
--features operator` musl-static; the computer image `--no-default-features`,
free of sqlx, axum and AWS (so this crate is outside workspace-hack).

## Recipes

- A use case lives in its domain crate behind its ports, tested there; this
  binary has no SQL, raw provider calls or policy. Add `src/<area>.rs` and a
  `main.rs` variant.
- `mail` runs under `email-service`; every other area but `runtime publish`
  under `agent-harness-service` (add `ENVIRONMENT=dev`), through the harness's
  internal routes:
  `doppler run --project agent-harness-service --config dev -- env ENVIRONMENT=dev cargo run -p teammates_admin -- channels list`
- `mail release` refuses a seated agent; `delete-orphan` deletes only an
  `orphan` mailbox ([runbook](../../docs/runbooks/firecracker-computers.md)).
- Commands that change what computers run ask for the typed channel name or
  computer id; `runtime set-desired` sends `--expected` and is refused if it
  changed; `runtime update`'s request file is never printed
  ([rollout](../../docs/runbooks/firecracker-computers-rollout.md)).
- `runtime publish` (feature `release`, needs `operator`) is the release
  workflow's: no control plane, CI's bucket key (`NIX_CACHE_URL`) and
  `GH_TOKEN`; use case `hosted_runtimes::domain::runtime_publish`. Only
  `release` links the AWS SDK; never enable it elsewhere.

## Checks

`cargo test -p teammates_admin` (also `--no-default-features`, whose updater
double is `src/guest/test-runtime-update`, and `--features release`); use cases are tested in `agent_mailbox`, `team_agents` (both
`--all-features`) and `hosted_runtimes`.

## Gotchas

- One environment per run, from its own Doppler config; prod needs explicit
  permission.
- Print ids, times and counts only: never mail, prompts, secrets, guest frames
  or content.
- A destructive command refuses anything this environment doesn't own and
  proceeds only after `confirm::typed` with the exact id.
- Read only the config an area needs, so one missing secret never blocks
  another area.
