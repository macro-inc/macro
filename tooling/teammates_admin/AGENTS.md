# teammates_admin

The one operator CLI for agent teammates: `mail` (agent mailboxes), `proxies`
(residential browser proxies), `computers` (Firecracker computers), `channels`
(teammate runtime release channels) and `runtime` (the desired runtime, and
one computer's update, through the control plane's `POST /internal/admin`,
`crates/teammates_control`); `guest serve` is the root guest daemon on an agent computer; its runtime commands run the update transaction in Rust (`guest/transaction`, on the script's files and lock until the cut-over) and keep outcomes until acked; `agent.deliver`/`remove` (`guest/agent.rs`) write `macro-agent-apply`'s files themselves. Add provisioning and removal under `agents`. Default features: `operator` (all but `guest`) and `mail` (Kafka's C library). The rollout
workflow builds `--no-default-features --features operator` musl-static; the computer image
`--no-default-features`, free of sqlx, axum and AWS (so this crate is outside workspace-hack).

## Recipes

- A new subcommand's use case lives in the owning domain crate behind its
  ports, tested there (like `agent_mailbox::domain::admin`); this binary has no
  SQL, raw provider calls or policy. Add `src/<area>.rs` and a `main.rs` variant.
- `mail` runs under `email-service`; every other area under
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

## Checks

`cargo test -p teammates_admin` (and `--no-default-features`; the guest's updater double is `src/guest/test-runtime-update`); use cases are tested in `agent_mailbox`,
`team_agents` (both `--all-features`) and `hosted_runtimes`.

## Gotchas

- One environment per run, from its own Doppler config; never accept a second
  environment's credentials. Running against prod needs explicit permission.
- Print ids, times and counts only: never mail, prompts, secrets, guest frames or content.
- A destructive command refuses anything this environment doesn't own and
  proceeds only after `confirm::typed` with the exact id.
- Read only the config an area needs, so one missing secret never blocks
  another area.
