# Local Passwords vault

Local-only OpenBao configuration and team provisioning for Passwords; the local
stack generator owns the container, volumes and generated credentials
(`xtask_local`'s `gen_compose.rs`, `local_env.rs`, `passwords_vault.rs`, which
backs `just passwords_provision`). Namespace, mount, policy and JWT role setup
lives in `../../openbao/openbao_provisioning.py`, shared with hosted dev.
Startup and provider checks: [README.md](README.md).

## Checks

- `python3 -m unittest discover -s infra/local/openbao -p 'test_*.py'`;
  `PASSWORDS_TEST_OPENBAO_PERSISTENCE=1` with `-p 'test_persistence.py'` runs
  the disposable Docker lifecycle check.
- After lifecycle changes, verify initialized state, JWT login, KV values and
  history, TOTP, bootstrap idempotency and audit redaction across container and
  stack restarts.

## Gotchas

- Preserve `/openbao/file/data`, `seal.key` and `bootstrap.json` together on
  the named volume: Postgres holds metadata only and cannot rebuild lost
  credentials or TOTP seeds. Restart or recreate with Compose without deleting
  volumes; xtask up/down can reset them, and init snapshots omit Raft.
- The bind-mounted `start.sh` and `local.hcl` must be readable by the
  container's `openbao` user.
- Keep bootstrap credentials out of git, service environments, logs and
  command history; runtime services never receive the bootstrap token.
- Keep the API loopback-bound and outside the browser proxy; bootstrap rejects
  remote origins and redirects. Never enable raw audit logging or reseed on an
  ordinary restart.
- `bootstrap.py` runs `bootstrap_root` first: the `macro-lifecycle` JWT mount
  with the templated `passwords-lifecycle` policy (read/delete on
  `team-<team_id claim>` only), plus the provisioner identity given
  `--provisioner-public-key` and `--provisioner-alg` (repeatable; `ES256` for
  DSS's KMS key). Each `team-<team-id>` role binds that exact team
  claim, no default policy, and a 60-second maximum token TTL.
- Retry only a newly mounted KV backend's temporary configuration failure, within
  a bound; other backend and authorization failures stay visible.
