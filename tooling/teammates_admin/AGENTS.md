# teammates_admin

## What it is

The one operator CLI for agent teammates (`teammates_admin`). It grows by
area: `mail` now (agent mailboxes at the mail provider); `proxies`
(residential browser proxies), `computers` (Firecracker hosts and
computers) and `agents` (provisioning status, finishing a removal) are to
move in as subcommands, not new binaries.

## Layout

- `src/main.rs`: the `clap` root; one `Command` variant per area, each a
  nested subcommand enum.
- `src/<area>.rs`: one module per area (`mail.rs`). It declares the config it
  needs (`macro_env_var::env_vars!`), composes its domain's services from that
  domain's own outbound adapters, and prints.
- `src/environment.rs`: the environment a command acts on (`ENVIRONMENT`).
- `src/confirm.rs`: `confirm::typed`, the typed-id confirmation every
  destructive command asks for.

## Adding a subcommand

1. Put the use case in the owning domain crate (a service method or a small
   operator service there, like `agent_mailbox::domain::admin`), behind its
   ports and tested there. This binary only composes and prints: no SQL, no
   raw provider calls, no policy.
2. Add `src/<area>.rs` with its `Subcommand` enum and `run`, and a variant in
   `main.rs`. Read only the config that area needs, so one area's missing
   secret never blocks another.
3. Document the area's config and recipes below.

## Rules

- One environment per run, from the environment's own Doppler config
  (`ENVIRONMENT` and that config's secrets). Never accept a second
  environment's credentials.
- Print ids, times and counts only: never mail, prompts, secrets or other
  content.
- A destructive command refuses anything this environment does not own,
  and goes ahead only after `confirm::typed` with the exact id.
- Running against prod needs explicit permission (root `CLAUDE.md`).

## Recipes

- `mail` reads `ENVIRONMENT`, `DATABASE_URL` and `DEADSIMPLE_API_KEY`, all in
  the `email-service` Doppler config of the environment:

  ```bash
  doppler run --project email-service --config dev -- \
    cargo run -p teammates_admin -- mail list
  doppler run --project email-service --config dev -- \
    cargo run -p teammates_admin -- mail release 'macro|<agent email>'
  doppler run --project email-service --config dev -- \
    cargo run -p teammates_admin -- mail delete-orphan <provider mailbox id>
  ```

  `list` places every mailbox of the shared provider account: `this-env`
  (with its agent), `other-env`, `orphan` (tagged as this environment's, in
  no row of its database), `recording` (this environment's, under ten
  minutes old: a create may still be recording it) or `untagged` (made
  before mailboxes were tagged; it may be another environment's).
  `delete-orphan` deletes only an `orphan`. `release` deletes the mailbox of
  one of this environment's agents no longer seated, through the same release
  as removing the agent; it refuses a seated agent, whose mailbox the
  reconciler would make again.

## Checks

- `cargo check -p teammates_admin`; its use cases are tested in their domain
  crates (`cargo test -p agent_mailbox --all-features`).
