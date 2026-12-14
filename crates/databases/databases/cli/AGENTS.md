# databases_cli

Command-line entry points that compose the databases family layers. Family guide: [`databases`](../AGENTS.md).

## Formula cell backfill

`backfill_formula_cells` lists live tables with formula columns by default.
Select the target with `--env <dev|prod>`. The CLI uses the selected deployment's
account-scoped Secrets Manager secret and verifies the primary RDS hostname and
TLS certificate. Use an AWS identity with access to the selected secret and
network access to MacroDB. Unset `DATABASE_URL`, all uppercase `PG*`,
`LOCAL_AWS_URL`, `AWS_ENDPOINT_URL*`, and `LOG_SENSITIVE_BODIES` before running.

```sh
cargo run -p databases_cli --bin backfill_formula_cells -- --env dev --json
```

`--dry-run` explicitly selects the default read-only preview. For writes, pass
`--execute` and confirm the resolved target at the terminal. Automated writes
require both `--execute` and `--yes`. Each table is processed independently.
Repeating the backfill leaves already-correct cells and their table versions intact.

The summary goes to stdout. Diagnostics, per-table execution progress, and
prompts go to stderr. With `--json`, stdout contains one JSON document and a
trailing newline. Preview output has `mode: "dry-run"` and a `tables` array of
`database_id` and `table_id` objects. Execution output has `mode: "execute"`
and counts for `table_count`, `changed`, `unchanged`, and `failed`.

Exit codes are 0 for success or help, 1 for operational or partial failure,
2 for invalid arguments, and 3 for refusal.

## Boundaries

Keep domain behavior in the core crate and I/O in the adapter crates.

## Checks

- `just rust-check -p databases_cli --all-targets`
- `just rust-test -p databases_cli` (unit and subprocess tests use local fixtures).
