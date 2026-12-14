# documents_cli

Command-line entry points that compose the documents family layers. Family guide: [`documents`](../AGENTS.md).

## Start here

- `Cargo.toml` lists the declared binary names.
- `src/` contains the entry points and their command arguments.

## Markdown content-location backfill

Use `backfill_markdown_content_location --env <dev|prod>`. The corresponding
family Just recipes select the environment in their names. The CLI reads the
selected deployment's MacroDB URL and service keys from Secrets Manager
in `us-east-1` using the operator's AWS credentials. It uses fixed service URLs
and a fixed document storage bucket for that deployment. Unset ambient
`DATABASE_URL`, `PG*`, service URL overrides and local AWS endpoint settings.
The CLI also rejects the old environment variables for the service keys and bucket.

The default previews changes. The sync-service `/exists` probe can persist a
document ID in a cold Durable Object. `--initialize-missing` also probes S3 for missing
sync documents. Add `--apply` to update lifecycle fields and, if requested,
initialize missing sync documents. Apply requires terminal confirmation (type
`y` in dev or `prod backfill` in prod) or `--yes`. Stdout carries the final
summary and cursor. Stderr carries progress and the prompt.

Exit statuses are 0 on success or help, 1 on operational failure, 2 for invalid
arguments and 3 for a refused target or confirmation.

## Orphaned email attachment scan

Run `enqueue_orphaned_email_attachments --env <dev|prod> --state-file <path>`.
Use a separate checkpoint per deployment and mode. The default preview uses
a read-only database connection. To queue attachments, pass `--apply` and
confirm the resolved target or pass `--yes` for automation. See the
[operator runbook](../../../../docs/runbooks/orphaned-email-attachment-scan.md)
for launch prerequisites, resume behavior, and JSON output.

## Boundaries

Keep domain behavior in the core crate and I/O in the adapter crates.

## Checks

- `just rust-check -p documents_cli --all-targets`
