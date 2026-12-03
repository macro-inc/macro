# teammates_admin

## What it is

The one operator CLI for agent teammates (`teammates_admin`). It has
`mail` for agent mailboxes and `proxies` for residential browser proxies.
Add Firecracker computer operations under `computers` and provisioning
and removal operations under `agents`.

## Layout

- `src/main.rs`: the `clap` root; one `Command` variant per area, each a
  nested subcommand enum.
- `src/<area>.rs`: one module per area. It declares the config it
  needs (`macro_env_var::env_vars!`), composes its domain's services from that
  domain's own outbound adapters (or, where the owning service holds the
  grant, calls its internal routes, as `proxies` does), and prints.
- `src/environment.rs`: the environment a command acts on (`ENVIRONMENT`).
- `src/confirm.rs`: `confirm::typed`, the typed-id confirmation every
  destructive command asks for.

## Adding a subcommand

1. Put the use case in the owning domain crate (a service method or a small
   operator service there, like `agent_mailbox_core::admin`), behind its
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

- `proxies` calls agent_harness_service's internal
  `/internal/browser-proxies/{import,status,drain}` routes at
  `AgentHarnessServiceUrl` with `INTERNAL_API_KEY` from the environment's
  `agent-harness-service` Doppler config. The service encrypts sign-ins
  with its own KMS grant, so the operator needs no AWS credentials or
  database access (the pool's KMS key policy admits only the service
  roles). That Doppler config has no `ENVIRONMENT`, so set it on the
  command:

  ```bash
  doppler run --project agent-harness-service --config dev -- \
    env ENVIRONMENT=dev cargo run -p teammates_admin -- \
    proxies import ./proxies.txt --country US
  doppler run --project agent-harness-service --config dev -- \
    env ENVIRONMENT=dev cargo run -p teammates_admin -- proxies status
  doppler run --project agent-harness-service --config dev -- \
    env ENVIRONMENT=dev cargo run -p teammates_admin -- proxies drain
  ```

  Import accepts one `host:port:username:password` per line and skips
  comments and blank lines. `--scheme` defaults to `http` and also accepts
  `https` and `socks5`. `--expires YYYY-MM-DD` is the provider's last day
  in UTC. The import adds or updates endpoints, revives unchanged bad
  proxies, and serves the waiting line. `status` prints pool counts.
  `drain` assigns free proxies to waiting computers that are still asking.
  Output contains counts and invalid line numbers only.

## Checks

- `cargo check -p teammates_admin`; its use cases are tested in their domain
  crates (`cargo test -p agent_mailbox_core -p agent_mailbox_inbound
  -p agent_mailbox_outbound --all-features` and
  `cargo test -p team_agents_core -p team_agents_inbound
  -p team_agents_outbound --all-features`).
