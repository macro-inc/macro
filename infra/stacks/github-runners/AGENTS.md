# github-runners stack

The self-hosted GitHub Actions runner the deploys depend on: one EC2 instance
in a private subnet of the shared VPC behind the `db-migrator` label
(`runners::DB_MIGRATOR` in `xtask_workflows`), which runs every MacroDB
migration, dev and prod, and the rollout jobs that need the databases.
Operation, recovery and rebuild: the
[runbook](../../../docs/runbooks/db-migrator-runner.md).

`user-data.sh` is the first boot: the AWS CLI, `sqlx-cli`, a `cargo` that only
forwards `cargo sqlx`, two runners in a memory-capped systemd slice, and
`register-db-migrator-runners`, which an admin runs once over Session Manager
to register and start them.

## Checks

From `infra/`: `bun run check`, `./node_modules/.bin/biome check stacks/github-runners`.
`shellcheck user-data.sh`. Preview, from this directory:
`pulumi preview --stack macro-inc/dev --diff`.

## Gotchas

- Deploys are manual and need explicit approval; the stack exists only in
  `dev` and is deliberately not in `services-config.json`.
- The stack has no secret: the registration token never passes through Pulumi
  or the user data, where any job on the box could read it.
- Any change to `user-data.sh` replaces the instance, and the new one serves
  no job until an admin registers it (runbook). A newer Ubuntu image does not
  replace it (`ignoreChanges: ['ami']`).
- Jobs on this runner must not build anything: there is no Rust toolchain or
  Nix on it, its `cargo` refuses everything but `cargo sqlx` (which deploys of
  older commits call), and the slice kills a job that needs more memory than
  it has.
