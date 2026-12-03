# Local Passwords vault

## What it is

Local-only OpenBao configuration and team provisioning for Passwords. The local
stack generator owns the container, instance volumes, and generated credentials.

## Start here

- `README.md`: startup, credentials, provisioning, and provider checks.
- `local.hcl`: storage, listener, seal, request timeout, and redacted audit device.
- `start.sh`: one-time seal key generation and initialization; restarts reuse both.
- `bootstrap.py`: local entrypoint and its loopback-only origin guard. The
  namespace, mount, policy, and JWT role setup lives in
  `../../openbao/openbao_provisioning.py`, which the hosted dev provisioning shares.
- `../../../tooling/xtask/crates/xtask_local/src/local/gen_compose.rs`: container
  and named-volume wiring; `local_env.rs` names the service's JWT signing key and
  `localstack.rs` creates it and writes its public PEM; `passwords_vault.rs`
  provisions every team after stack up and backs `just passwords_provision` for
  teams created later.

## Scope

- Owns local OpenBao lifecycle and provisioning only. Hosted dev and production
  require separately approved infrastructure and identities.
- Product authorization and provider operations belong in `crates/passwords`.

## Checks

- `python3 -m unittest discover -s infra/local/openbao -p 'test_*.py'` from the
  repository root; follow the README to enable real-provider checks.
- `PASSWORDS_TEST_OPENBAO_PERSISTENCE=1 python3 -m unittest discover -s
  infra/local/openbao -p 'test_persistence.py'`: disposable Docker lifecycle check.
- After lifecycle changes, verify initialized state, JWT login, KV values/history,
  TOTP, bootstrap idempotency, and audit redaction across container and stack restarts.
- Run `just check` after changes.

## Gotchas

- Make the bind-mounted public `start.sh` and `local.hcl` readable by the
  container's `openbao` user; private checkouts may need temporary read permission.

- Preserve `/openbao/file/data`, `seal.key`, and `bootstrap.json` together on the
  named volume; Postgres stores metadata only and cannot reconstruct lost
  credentials or TOTP seeds.
- Keep bootstrap credentials out of git, service environments, and logs. Read them
  through local credential files rather than putting tokens in command history.
- Keep the API loopback-bound and outside the browser proxy; bootstrap rejects
  remote origins and redirects.
- Never enable raw audit logging or reseed as part of an ordinary restart.
- Use Compose restart or recreation without volume deletion to preserve an
  instance; xtask up/down can reset metadata or volumes, and init snapshots omit Raft.

## Related

- [Passwords design](../../../docs/design/passwords.md)
- [Running locally](../../../docs/development/running-locally.md)

- `bootstrap.py` runs `bootstrap_root` before the teams: parent JWT mount
  `macro-lifecycle` with the templated `passwords-lifecycle` policy (read/delete
  on `team-<team_id claim>` only), plus the scoped provisioner identity when
  given `--provisioner-public-key` (the stack passes the service's Passwords
  public key and issuer with `--provisioner-alg ES256`, so its provisioner can log in). Each team gets a `team-<team-id>` role bound
  to the lifecycle subject/audience and that exact team claim, with
  `user_claim=team_id`, no default policy, and 60-second maximum token TTL.
  Runtime services never receive the local bootstrap token.
- Provider cleanup tests delete their own synthetic namespaces and verify
  cross-team deletion denial, missing-role failure, and asynchronous completion.

- Retry only a newly mounted KV backend's temporary configuration failure within
  a bound; existing backend and authorization failures must remain visible.
