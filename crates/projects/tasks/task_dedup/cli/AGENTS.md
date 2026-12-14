# task_dedup_cli

Command-line entry points that compose the task dedup family layers. Family guide: [`task_dedup`](../AGENTS.md).

## Boundaries

Keep domain behavior in the core crate and I/O in the adapter crates.

## Checks

- `just rust-check -p task_dedup_cli --all-targets`

## Operator commands

`backfill_task_embeddings` and `pull_task_corpus` require `--env local|dev|prod`. Dev and prod resolve the selected RDS primary and lexical credential from account-scoped Secrets Manager and connect to Postgres with hostname verification and the bundled us-east-1 RDS CA using the AWS SDK credential chain. Unset ambient `DATABASE_URL`, `LOCAL_AWS_URL`, `AWS_ENDPOINT_URL*`, and remote credential overrides for dev/prod; unset `PG*`, `LOG_SENSITIVE_BODIES`, and service URL overrides for every run.

Local targets use `127.0.0.1:5432/macrodb` and lexical at `localhost:8096`. Unset `HTTP_PROXY` and `ALL_PROXY` for local runs. Export `INTERNAL_API_SECRET_KEY` for local lexical access and `OPENAI_API_KEY` for local embedding writes.

- `backfill_task_embeddings --env dev --limit 100 --json` previews task selection (read-only). Add `--force` to include embedded tasks, `--execute` to write embeddings, or `--execute --clear` to truncate the table. Writes require stdin/stderr terminals and the exact reply shown on stderr, or `--yes` with `--execute`.
- `pull_task_corpus --env dev --out-title-only titles.json --out-with-body bodies.json --json` reads recent tasks (read-only) and screens sensitivity via the agent model router (`ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `CEREBRAS_API_KEY`, `FIREWORK_API_KEY`, `GOOGLE_GENERATIVE_AI_API_KEY`). Repeatable `--id` with `--out` skips the model call and still anonymizes email addresses.
- `expand_eval_corpus` runs strictly on local fixtures and the agent model router (no `--env` flag or DB access): `generate --per-scenario 8 --out synthetic.json` synthesizes label-verified pairs across the four scenarios; `mine --prod titles.json --prod bodies.json --per-scenario 8 --out mined.json` mines pairs from anonymized snapshots. Both accept global non-zero `--concurrency` (default 6) and `--json`.

All three binaries write results to stdout and progress, tracing, and errors to stderr. `--json` writes one newline-terminated summary document (mode, paths, counts, and per-scenario counts for expand). Exit codes: 0 success, 1 operational failure or partial backfill, 2 invalid arguments, 3 refused targeting or confirmation (backfill/pull).
