# teammates_admin

## What it is

The one operator CLI for agent teammates: `mail` (agent mailboxes),
`proxies` (residential browser proxies) and `computers` (Firecracker
computer operations). Add provisioning and removal under `agents`.

## Start here

- `src/main.rs`: the `clap` root; one `Command` variant per area.
- `src/<area>.rs`: one module per area; reads only the config it needs
  (`macro_env_var::env_vars!`), composes its domain's services, and prints.
- `src/harness.rs`: `Harness`, agent_harness_service's internal routes
  (`INTERNAL_API_KEY`) for areas whose service holds the grant.
- `src/environment.rs` (`ENVIRONMENT`), `src/confirm.rs` (`confirm::typed`).

## Recipes

- New subcommand: put the use case in the owning domain crate behind its
  ports and test it there (like `agent_mailbox::domain::admin`); this binary
  has no SQL, raw provider calls or policy. Then add `src/<area>.rs` with its
  `Subcommand` and `run`, a variant in `main.rs`, and its recipe below.
- `mail` (config `email-service`, which has `ENVIRONMENT`):

  ```bash
  doppler run --project email-service --config dev -- \
    cargo run -p teammates_admin -- mail list   # or release / delete-orphan
  ```

  `release 'macro|<agent email>'` refuses a seated agent;
  `delete-orphan <provider mailbox id>` deletes only a mailbox `list` marks
  `orphan`.
- `proxies` and `computers` (config `agent-harness-service`, which lacks
  `ENVIRONMENT`; the service holds the KMS grant, so no AWS access needed):

  ```bash
  doppler run --project agent-harness-service --config dev -- \
    env ENVIRONMENT=dev cargo run -p teammates_admin -- \
    proxies import ./proxies.txt --country US   # or status / drain
  doppler run --project agent-harness-service --config dev -- \
    env ENVIRONMENT=dev cargo run -p teammates_admin -- \
    computers redeliver <computer id>
  ```

  Proxy import takes `host:port:username:password` lines (`--scheme`,
  `--expires YYYY-MM-DD` in UTC). `redeliver` re-hands a running teammate its
  environment ([runbook](../../docs/runbooks/firecracker-computers.md#re-hand-a-teammate-its-environment)).

- `channels` and `runtime` call agent_harness_service's internal
  `/internal/release-channels*` and `/internal/runtime-updates*` routes
  (`hosted_runtimes::inbound::operator_router`) the same way as `proxies`:
  the harness holds the database, the release catalog and the bucket.

  ```bash
  doppler run --project agent-harness-service --config dev -- \
    env ENVIRONMENT=dev cargo run -p teammates_admin -- channels list
  doppler run --project agent-harness-service --config dev -- \
    env ENVIRONMENT=dev cargo run -p teammates_admin -- \
    channels set-candidate stable 1.4.0
  doppler run --project agent-harness-service --config dev -- \
    env ENVIRONMENT=dev cargo run -p teammates_admin -- \
    runtime update --computer <id> --request ./request.json --wait
  ```

  `channels` has `list`, `show`, `create`, `edit`, `set-candidate`,
  `set-target`, `promote`, `pause`, `resume` and `pin`; the ones that change
  what computers run ask for the typed channel name or computer id. The
  harness checks versions against the release catalog and refuses an
  `edit` made from settings that changed since. `runtime update` is dev
  only (releases go through `channels`); its request file is
  `{version, digest, url}` with a presigned URL, read and never printed.
  The Agent runtime rollout workflow runs it. See the
  [rollout runbook](../../docs/runbooks/firecracker-computers-rollout.md).

## Checks

- `cargo test -p teammates_admin`; use cases are tested in their crates
  (`cargo test -p agent_mailbox --all-features`,
  `cargo test -p team_agents --all-features`, `cargo test -p hosted_runtimes`).

## Gotchas

- One environment per run, from that environment's own Doppler config; never
  accept a second environment's credentials.
- Print ids, times and counts only: never mail, prompts, secrets or content.
- A destructive command refuses anything this environment doesn't own and
  proceeds only after `confirm::typed` with the exact id.
- Read only the config an area needs, so one area's missing secret never
  blocks another.
- Running against prod needs explicit permission.
