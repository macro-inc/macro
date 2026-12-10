# `cleanup_unused_sfs`

Operator CLI for validating and deleting unused Static File Service (SFS) files
and their corresponding `public.email_sfs_mappings` rows in PostgreSQL.

The command runs in **dry-run mode by default**: without `--execute`, it
streams and strictly validates every UUID in the input file and prints the
planned target and count without opening any SFS or database connections.

## Purpose

Part of the three-step orphan cleanup workflow:

1. `find_used_sfs_ids` — finds SFS UUIDs referenced in email message bodies
2. `find_unused_sfs_ids` — compares all mappings against used UUIDs to find orphans
3. `cleanup_unused_sfs` — validates the UUID file and deletes unused SFS files and mappings

## Usage

```bash
# Dry-run preview (default: validates all UUIDs, zero SFS/DB connections)
cargo run -p email_service --bin cleanup_unused_sfs -- \
  --env local \
  --uuids-file unused_sfs_uuids.txt

# Dry-run JSON summary
cargo run -p email_service --bin cleanup_unused_sfs -- \
  --env dev \
  --uuids-file unused_sfs_uuids.txt \
  --json

# Interactive destructive execution (prompts on stderr for exact 'yes')
DATABASE_URL="postgres://user:password@127.0.0.1:5432/macrodb?sslmode=disable" \
INTERNAL_AUTH_KEY="<your-internal-auth-key>" \
  cargo run -p email_service --bin cleanup_unused_sfs -- \
    --env local \
    --uuids-file unused_sfs_uuids.txt \
    --execute

# Unattended execution with JSON report on stdout
DATABASE_URL="postgres://user:password@macro-db-dev.example.com:5432/macrodb?sslmode=require" \
INTERNAL_AUTH_KEY="<your-internal-auth-key>" \
  cargo run -p email_service --bin cleanup_unused_sfs -- \
    --env dev \
    --uuids-file unused_sfs_uuids.txt \
    --batch-size 50 \
    --concurrency 5 \
    --execute --yes --json
```

### Example `.env`

```env
SFS_URL="https://static-file-service.macro.com"
INTERNAL_AUTH_KEY="<your-internal-auth-key>"
DESTINATION_URL_PREFIX="https://static-file-service.macro.com/file/"
BULK_BATCH_SIZE="50"
BULK_CONCURRENCY="5"
```

## Options

| Flag | Required | Description |
| --- | --- | --- |
| `--env <local\|dev\|prod>` | Yes | Target environment. Refuses startup if ambient `ENVIRONMENT` disagrees. |
| `--uuids-file <PATH>` | No | Path to newline-delimited UUID file. Defaults to `UNUSED_UUIDS_FILE` or `unused_sfs_uuids.txt`. |
| `--sfs-url <URL>` | No | Override Static File Service base URL (validated against `--env`). Defaults to `service_urls::StaticFileServiceUrl::default_for_environment(env)` (or validated `SFS_URL` / `OVERRIDE_STATIC_FILE_SERVICE_URL`). |
| `--destination-url-prefix <URL>` | No | Override `email_sfs_mappings.destination` prefix (origin must match the resolved SFS URL and path must end with `/file/`). Defaults to `DESTINATION_URL_PREFIX` or `<resolved-sfs-url>/file/`. |
| `--batch-size <1..=100>` | No | UUIDs per SFS bulk-delete request (`1..=100`). Defaults to `BULK_BATCH_SIZE` or `50`. |
| `--concurrency <N>` | No | Concurrent bulk-delete batches (`>= 1`). Defaults to `BULK_CONCURRENCY` or `5`. |
| `--execute` | No | Perform live SFS and PostgreSQL deletions. Without `--execute`, only validates UUIDs and prints the plan. |
| `--yes` | No | Skip the interactive stderr confirmation prompt (requires `--execute`). |
| `--json` | No | Emit a single-line JSON report followed by a newline on stdout. |

## Environment Variables

| Variable | Required | Description |
| --- | --- | --- |
| `DATABASE_URL` | `--execute` | PostgreSQL connection URL. Validated whenever set (`local` requires loopback; `dev`/`prod` require a non-loopback host, no `*.localhost` or shorthand IPv4, cross-env host guard, and `sslmode` in `require`/`verify-ca`/`verify-full`). |
| `INTERNAL_AUTH_KEY` | `--execute` | Internal auth key sent as `x-internal-auth-key` to SFS. Validated whenever set and redacted from all logs and errors. |
| `SFS_URL` | No | Optional SFS base URL override (validated against `--env`). |
| `OVERRIDE_STATIC_FILE_SERVICE_URL` | No | Standard `service_urls` override (always validated against `--env`; fails if cross-env or if it conflicts with `SFS_URL`). |
| `DESTINATION_URL_PREFIX` | No | Optional destination URL prefix override (origin must match resolved SFS URL and path must end with `/file/`). |
| `UNUSED_UUIDS_FILE` | No | Fallback path when `--uuids-file` is omitted (default: `unused_sfs_uuids.txt`). |
| `BULK_BATCH_SIZE` | No | Fallback batch size (`1..=100`, default: `50`). |
| `BULK_CONCURRENCY` | No | Fallback concurrency (`>= 1`, default: `5`). |
| `ENVIRONMENT` | No | If set, must agree with `--env` or startup is refused with exit code `3`. |

Ambient `PG*` variables and `LOG_SENSITIVE_BODIES` are always refused with exit
code `3`.

## Safety and Deletion Behavior

1. **Strict input validation**: every non-empty line in `--uuids-file` is parsed
   as a strict UUID before prompting, connecting, or issuing any delete request.
   Malformed or path-traversal lines fail cleanly without echoing line contents.
2. **Interactive confirmation gate**: `--execute` without `--yes` requires an
   interactive TTY on stdin and stderr, prints the resolved environment,
   sanitized database (`host:port/db`), SFS URL, destination URL prefix, UUIDs
   file path, and UUID count to stderr, and requires exact `yes` + newline
   (failing closed on EOF, non-TTY, or any other response with exit code `3`).
3. **SFS first, then PostgreSQL**:
   - Sends batches of up to `--batch-size` UUIDs to `POST /internal/file/bulk-delete`
     with bounded `--concurrency`, falling back to individual `DELETE /internal/file/{uuid}`
     requests if a bulk request fails.
   - Classifies `404` / `"not found"` as `sfs_already_deleted` (not an error).
   - Deletes rows from `public.email_sfs_mappings` **only** for files deleted
     from SFS in this run.

## Streams and Exit Codes

- **stdout**: structured report (human-readable text or single-line JSON with
  `--json`). Empty on errors and refusals.
- **stderr**: interactive confirmation prompts, progress updates, tracing
  diagnostics (filtered to `cleanup_unused_sfs`), and errors. Never echoes DB
  passwords, `INTERNAL_AUTH_KEY`, or raw input lines.

| Exit code | Meaning |
| --- | --- |
| `0` | Success (dry-run validated cleanly, or execute completed with zero SFS, DB, or read errors). |
| `1` | Operational or partial failure (missing execute config, unreadable or malformed UUIDs file, connection failure, or one or more SFS/DB/read errors during execution). |
| `2` | CLI argument usage error (`clap`). |
| `3` | Safety or confirmation refusal (ambient `ENVIRONMENT`/`PG*`/`LOG_SENSITIVE_BODIES`/`OVERRIDE_STATIC_FILE_SERVICE_URL` mismatch, invalid/cross-env target URLs, non-TTY `--execute` without `--yes`, or declined confirmation). |
