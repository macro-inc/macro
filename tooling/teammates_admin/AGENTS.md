# teammates_admin

## What it is

The one operator CLI for agent teammates (`teammates_admin`). It has
`mail` for agent mailboxes, `proxies` for residential browser proxies,
`computers` for Firecracker computer operations, `channels` for teammate
runtime release channels, `runtime` for the runtime every teammate runs
and one computer's update, and `images` for published images and the image
each family of computers runs. Add provisioning and removal operations under `agents`.

## Layout

- `src/main.rs`: the `clap` root; one `Command` variant per area, each a
  nested subcommand enum.
- `src/<area>.rs`: one module per area. It declares the config it
  needs (`macro_env_var::env_vars!`), composes its domain's services from that
  domain's own outbound adapters (or, where the owning service holds the
  grant, calls its internal routes, as `proxies` does), and prints.
- `src/harness.rs`: `Harness`, agent_harness_service's internal routes
  with `INTERNAL_API_KEY`, for every area whose service holds the grant.
- `src/control_plane.rs`: `ControlPlane`, the teammates control plane's one
  endpoint (`POST /internal/admin`) with `TEAMMATES_OPERATOR_KEY` and, in a
  GitHub Actions run, `GITHUB_RUN_ID` as the audited actor. Areas move onto
  it one by one (`runtime` and `images` so far), each clap command mapping straight onto
  its area's command.
- `src/environment.rs`: the environment a command acts on (`ENVIRONMENT`).
- Feature `mail` (default) holds the `mail` area, whose direct provider and
  MacroDB adapters link Kafka's C library; without it the binary builds
  musl-static, as the Agent runtime rollout workflow builds it.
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

- `computers` calls agent_harness_service's internal routes the same way
  as `proxies`. `computers redeliver <agent>` hands a running agent teammate
  its environment again (after a change to what enrollment writes); the
  agent is its computer's id or its user id (`macro|<agent email>`):

  ```bash
  doppler run --project agent-harness-service --config dev -- \
    env ENVIRONMENT=dev cargo run -p teammates_admin -- \
    computers redeliver <computer id>
  ```

  It asks for the typed id unless `--yes`, prints the computer, generation
  and whether the environment was handed over, and fails when it was not.
  See [Re-hand a teammate its environment](../../docs/runbooks/firecracker-computers.md#re-hand-a-teammate-its-environment).

- `channels` calls agent_harness_service's internal
  `/internal/release-channels*` routes
  (`hosted_runtimes::inbound::operator_router`) the same way as `proxies`.
  It has `list`, `show`, `create`, `edit`, `set-candidate`, `set-target`,
  `promote`, `pause`, `resume` and `pin`; it is to be removed once
  `runtime set-desired` is in use.

- `runtime` sends the control plane's `runtime` commands
  (`POST /internal/admin`) with `TEAMMATES_OPERATOR_KEY` from the same
  `agent-harness-service` Doppler config (locally, the `local` project's
  config; xtask_local gives the harness `local-teammates-operator-key`):

  ```bash
  doppler run --project agent-harness-service --config dev -- \
    env ENVIRONMENT=dev cargo run -p teammates_admin -- runtime desired
  doppler run --project agent-harness-service --config dev -- \
    env ENVIRONMENT=dev cargo run -p teammates_admin -- \
    runtime set-desired 3.0.148
  doppler run --project agent-harness-service --config dev -- \
    env ENVIRONMENT=dev cargo run -p teammates_admin -- \
    runtime update --computer <id> --request ./request.json --wait
  ```

  `set-desired <version|newest>` makes a release (or the newest of its
  major, followed as new ones land) what every computer runs; the harness
  rolls it to all of them at once. It sends the desired version it read
  (`--expected <version|unset>` to name it) and is refused if that changed.
  `update` tries one build on one computer; its request file is
  `{version, digest, url}` with a presigned URL, read and never printed. Both
  ask for the typed version or computer id unless `--yes`. The Agent runtime
  rollout workflow runs `update --yes`. See the
  [rollout runbook](../../docs/runbooks/firecracker-computers-rollout.md).

- `images` sends the control plane's `images` commands the same way:

  ```bash
  doppler run --project agent-harness-service --config dev -- \
    env ENVIRONMENT=dev cargo run -p teammates_admin -- images status
  doppler run --project agent-harness-service --config dev -- \
    env ENVIRONMENT=dev cargo run -p teammates_admin -- \
    images publish --version macro-box-agent/2026-12-04a \
    --manifest target/firecracker-image/files.json --by "$USER"
  doppler run --project agent-harness-service --config dev -- \
    env ENVIRONMENT=dev cargo run -p teammates_admin -- \
    images set-desired agent macro-box-agent/2026-12-04a --by "$USER"
  ```

  `publish` records an image whose files the image workflow uploaded (its
  `files.json`); the harness then stages it on every admitting host, and
  `releases` (the newest) says once it is staged; `wait-staged <version>`
  waits for that (`--timeout-minutes`, default 180) and fails if it is not
  published. Only a staged image may be set desired. `set-desired <regular|agent>
  <version>` makes a published image what that family's computers run; the
  harness upgrades every running one onto it. It sends the desired version
  it read (`--expected <version|unset>` to name it) and asks for the typed
  version unless `--yes`.

## Checks

- `cargo test -p teammates_admin`; its use cases are tested in their domain
  crates (`cargo test -p agent_mailbox --all-features`,
  `cargo test -p team_agents --all-features` and
  `cargo test -p hosted_runtimes`).
