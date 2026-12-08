# task_dedup_cli

Command-line entry points that compose the task dedup family layers. Family guide: [`task_dedup`](../AGENTS.md).

## Boundaries

Keep domain behavior in the core crate and I/O in the adapter crates.

## Checks

- `cargo check -p task_dedup_cli --all-targets`

## Operator commands

Both commands require `--env local|dev|prod`. Dev and prod resolve the
selected RDS primary and lexical credential from account-scoped Secrets Manager
and connect to Postgres with hostname verification and the bundled us-east-1
RDS CA. Authenticate with the AWS SDK credential chain. Unset ambient
`DATABASE_URL`, `LOCAL_AWS_URL`, `AWS_ENDPOINT_URL*`, and remote credential
overrides for dev/prod. Unset `PG*`, `LOG_SENSITIVE_BODIES`, and service URL
overrides for every run.

Local targets use the default host-published stack at `127.0.0.1:5432/macrodb`
and lexical at `localhost:8096`. Unset `HTTP_PROXY` and `ALL_PROXY` for local
runs. Export `INTERNAL_API_SECRET_KEY` for local lexical access and
`OPENAI_API_KEY` for local embedding writes.

- `backfill_task_embeddings --env dev --limit 100 --json` previews task
  selection using a read-only database session. Add `--force` to include
  tasks that already have embeddings. Add `--execute` to write embeddings,
  or `--execute --clear` to truncate the embedding table. Writes require
  stdin and stderr terminals and the exact reply shown on stderr. Pass
  `--yes` with `--execute` for an unattended write.
- `pull_task_corpus --env dev --out-title-only titles.json --out-with-body
  bodies.json --json` reads recent tasks and writes two local fixtures.
  The source database session is always read-only. Recency mode uses the
  agent model router's provider credentials (`ANTHROPIC_API_KEY`,
  `OPENAI_API_KEY`, `CEREBRAS_API_KEY`, `FIREWORK_API_KEY`, and
  `GOOGLE_GENERATIVE_AI_API_KEY`) for sensitivity screening. Use repeatable
  `--id` with `--out` for manually vetted documents. That mode skips the
  model call and still anonymizes email addresses.
- `expand_eval_corpus` works from local fixtures and model calls.

Both operators write results to stdout and diagnostics to stderr. `--json`
writes one newline-terminated summary. Backfill summaries report the mode and,
when applicable, counts of selected, succeeded, and failed tasks. Pull
summaries report the mode, counts, and output paths. Exit status is 0 for
success, 1 for an operational failure or partial backfill, 2 for invalid
arguments, and 3 when targeting or confirmation is refused.
