# `backfill_contacts`

Operator CLI for backfilling sent-email contacts for one or more Macro user IDs
into `contacts_service`.

It creates contacts for every address the user has sent mail to, as written
(lowercased, plus tags kept), except mail that is now in spam or trash.

The command runs in **dry-run mode by default** and publishes to SQS only when
`--execute` is passed and confirmed.

## Usage

```bash
# Dry-run preview against local stack (default; reads PostgreSQL only)
DATABASE_URL="postgres://user:password@127.0.0.1:5432/macrodb?sslmode=disable" \
  cargo run -p email_service --bin backfill_contacts -- \
    --env local \
    --macro-id "macro|user@example.com"

# Execute interactively (prompts on stderr for 'yes')
DATABASE_URL="postgres://user:password@127.0.0.1:5432/macrodb?sslmode=disable" \
LOCAL_AWS_URL="http://127.0.0.1:4566" \
  cargo run -p email_service --bin backfill_contacts -- \
    --env local \
    --macro-id "macro|user@example.com,macro|other@example.com" \
    --execute

# Unattended execution with JSON report on stdout
DATABASE_URL="postgres://..." \
  cargo run -p email_service --bin backfill_contacts -- \
    --env dev \
    --macro-id "macro|user@example.com" \
    --execute --yes --json
```

## Options

| Flag | Required | Description |
| --- | --- | --- |
| `--env <local\|dev\|prod>` | Yes | Target environment. Refuses startup if ambient `ENVIRONMENT` disagrees. |
| `--macro-id <MACRO_USER_ID>` | No* | Macro user ID (`macro\|<email>`). Repeatable and/or comma-separated. Falls back to `MACRO_IDS` when omitted. |
| `--contacts-queue <QUEUE>` | No | Override contacts SQS queue name or URL (validated against `--env`). Defaults to `macro_queues::ContactsQueue::default_for_environment(env)`. |
| `--execute` | No | Publish discovered contacts to SQS. Without `--execute`, the CLI only previews counts. |
| `--yes` | No | Skip the interactive stderr confirmation prompt (requires `--execute`). |
| `--json` | No | Emit a single-line JSON report followed by a newline on stdout. |

\*At least one macro user ID must be supplied via `--macro-id` or `MACRO_IDS`.

## Environment Variables

| Variable | Required | Description |
| --- | --- | --- |
| `DATABASE_URL` | Yes | PostgreSQL connection URL. `local` requires a loopback host; `dev`/`prod` require a non-loopback host and TLS (`sslmode=require`, `verify-ca`, or `verify-full`). |
| `MACRO_IDS` | Conditional | Comma-separated fallback list of Macro user IDs when `--macro-id` is omitted. |
| `CONTACTS_QUEUE` | No | Optional SQS queue name or URL override (validated against `--env`). |
| `OVERRIDE_CONTACTS_QUEUE` | No | Standard `macro_queues` override (validated against `--env`; fails if it conflicts with `CONTACTS_QUEUE`). |
| `LOCAL_AWS_URL` / `AWS_ENDPOINT_URL` / `AWS_ENDPOINT_URL_SQS` | Local `--execute` | Local SQS endpoint for `--env local --execute` (unless `CONTACTS_QUEUE` is already a loopback URL). Refused for `dev` and `prod`. |
| `POSTHOG_API_KEY` | No | Optional PostHog project key for reading `contacts-list-writes`; omitted leaves list-aware writes off outside local. |
| `OVERRIDE_POSTHOG_URL` | No | Optional PostHog origin override (the typed `PosthogUrl`). |
| `ENVIRONMENT` | No | If set, must agree with `--env` or the CLI refuses with exit code `3`. |

Ambient `PG*` variables and `LOG_SENSITIVE_BODIES` are always refused (exit code
`3`).

## Streams and Exit Codes

- **stdout**: structured report (human-readable text or single-line JSON with
  `--json`).
- **stderr**: interactive confirmation prompts, progress, tracing diagnostics,
  and errors (never prints DB credentials, PostHog keys, or user/contact email
  addresses).

| Exit code | Meaning |
| --- | --- |
| `0` | Success (all requested macro IDs processed cleanly). |
| `1` | Operational or partial failure (missing config, connection error, missing link, or per-ID read/publish error). |
| `2` | CLI argument usage error (`clap`). |
| `3` | Safety or confirmation refusal (env/queue/DB mismatch, ambient `PG*` or `LOG_SENSITIVE_BODIES`, non-TTY `--execute` without `--yes`, or declined confirmation). |
