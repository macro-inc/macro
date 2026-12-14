# hosted_runtimes_cli

Command-line entry points that compose the hosted runtimes family layers. Family guide: [`hosted_runtimes`](../AGENTS.md).

## Start here

- `Cargo.toml` lists the declared binary names.
- `src/` contains the entry points and their command arguments.

## Boundaries

Keep domain behavior in the core crate and I/O in the adapter crates.

## Image upgrades

`image-upgrade start` records a manual dev rollout and `image-upgrade wait`
monitors it. Both require `--environment dev` (alias `--env`) and
`--database-url-file <path>`. The file must contain the PostgreSQL URL for
the `macro-db-dev` RDS primary in `us-east-1`, on port 5432 and database
`macrodb`. The CLI verifies the exact RDS hostname and regional CA. Unset
`DATABASE_URL`, uppercase `PG*`, `LOG_SENSITIVE_BODIES`, and AWS endpoint overrides.

```sh
image-upgrade start --environment dev --database-url-file db.url \
  --manifest manifest.json --computers 00000000-0000-7000-8000-000000000001 \
  --created-by https://github.com/example/repo/actions/runs/123
image-upgrade wait --environment dev --database-url-file db.url --upgrade-id <id>
```

Use `--every-agent-computer` to target every agent computer in dev.
See the [rollout runbook](../../../../../docs/runbooks/firecracker-computers-rollout.md)
for the `--manifest` format.
`start` prompts on stderr with the target and requires terminals on both
stdin and stderr. Automation passes `--yes` to approve the write.

By default `start` writes just the upgrade ID and a newline to stdout, and
`wait` writes its final summary there. `--json` writes one newline-terminated
object with `upgrade_id` for `start`, or `upgrade_id`, `image`, `state`,
`timed_out` and `computers` for a completed or timed-out `wait`.
Each computer includes `computer_id`, `state`, `old_image` and `new_image`.
Progress and diagnostics go to stderr. Exit codes are 0 for success,
1 for operational failure, 2 for invalid CLI arguments, and 3 for refused starts.

## Checks

- `just rust-test -p hosted_runtimes_cli --bin image-upgrade`
- `just rust-check -p hosted_runtimes_cli --all-targets`
