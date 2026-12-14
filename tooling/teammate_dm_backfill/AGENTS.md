# teammate_dm_backfill

`backfill_teammate_dms` repairs missing DMs after missed team membership
events. It composes the teams roster and channels APIs, so the command lives
in `tooling/`.

## Run

```bash
cargo run -p teammate_dm_backfill --bin backfill_teammate_dms -- --env dev --json
cargo run -p teammate_dm_backfill --bin backfill_teammate_dms -- --env prod --execute
```

- The command requires `--env dev` or `--env prod`. Use operator AWS credentials
  with access to the matching Secrets Manager secret (`macro-db-dev` or
  `macro-db-prod`) and run from a host that can reach the selected RDS primary
  by its DNS name. TLS verifies that hostname using the embedded regional RDS
  CA bundle.
- Unset `DATABASE_URL`, `PG*`, `LOCAL_AWS_URL`, `AWS_ENDPOINT_URL*`, and
  `LOG_SENSITIVE_BODIES` before running. AWS profile endpoint overrides are
  unsupported.
- Preview counts prospective roster pairs, including pairs with existing DMs,
  over a read-only connection. Only `--execute` selects writes. Use
  `--execute --yes` for approved automation. Writes to dev or prod need explicit
  permission (root [CLAUDE.md](../../CLAUDE.md)).
- Stdout carries the final summary. `--json` emits one newline-terminated
  object with `mode` (`dry_run` or `execute`), `teams_processed`,
  `pairs_considered`, `created`, `existing`, and `failed`. The last field counts
  roster or DM failures. `created` and `existing` are zero in previews.
- Exit codes are 0 for success or help, 1 for operational failure including
  completed scans with failures, 2 for invalid arguments, and 3 for refusals.

## Checks

- `just rust-test -p teammate_dm_backfill` exercises targeting, approval, and
  output without AWS or database calls.
