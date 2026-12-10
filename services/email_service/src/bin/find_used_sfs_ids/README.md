# `find_used_sfs_ids`

Operator CLI for scanning `public.email_messages.body_html_sanitized` in
PostgreSQL (strictly read-only) to find all Static File Service (SFS) UUIDs
referenced in email message bodies.

## Purpose

Part of the three-step orphan cleanup workflow:

1. **`find_used_sfs_ids`** — scans email HTML bodies to collect referenced SFS UUIDs
2. `find_unused_sfs_ids` — compares all mappings against used UUIDs to find orphans
3. `cleanup_unused_sfs` — validates the UUID file and deletes unused SFS files and mappings

## Usage

```bash
# Scan local database using the local SFS domain default (localhost:8100)
DATABASE_URL="postgres://user:password@127.0.0.1:5432/macrodb?sslmode=disable" \
  cargo run -p email_service --bin find_used_sfs_ids -- \
    --env local

# Scan dev database with custom output paths and single-line JSON report on stdout
DATABASE_URL="postgres://user:password@macro-db-dev.example.com:5432/macrodb?sslmode=require" \
  cargo run -p email_service --bin find_used_sfs_ids -- \
    --env dev \
    --message-ids-file dev_message_ids.txt \
    --used-uuids-file dev_used_sfs_uuids.txt \
    --fetch-batch-size 2000 \
    --progress-batch-size 5000 \
    --prefetch-batches 4 \
    --json

# Replace an existing --used-uuids-file interactively (prompts on stderr for exact 'yes')
DATABASE_URL="postgres://user:password@127.0.0.1:5432/macrodb?sslmode=disable" \
  cargo run -p email_service --bin find_used_sfs_ids -- \
    --env local \
    --used-uuids-file used_sfs_uuids.txt \
    --overwrite

# Replace an existing --used-uuids-file unattended
DATABASE_URL="postgres://user:password@macro-db-dev.example.com:5432/macrodb?sslmode=require" \
  cargo run -p email_service --bin find_used_sfs_ids -- \
    --env dev \
    --used-uuids-file used_sfs_uuids.txt \
    --overwrite --yes --json
```

## Options

| Flag | Required | Description |
| --- | --- | --- |
| `--env <local\|dev\|prod>` | Yes | Target environment. Refuses startup if ambient `ENVIRONMENT` disagrees. |
| `--sfs-domain <HOST[:PORT]>` | No | SFS host (with optional port) to match in HTML bodies. Defaults to the host[:port] from `service_urls::StaticFileServiceUrl::default_for_environment(env)` (or validated `SFS_DOMAIN`). |
| `--message-ids-file <PATH>` | No | Path to cache or load message IDs. Defaults to `MESSAGE_IDS_FILE` or `message_ids.txt`. |
| `--used-uuids-file <PATH>` | No | Path to write discovered SFS UUIDs (must be distinct from `--message-ids-file` and the resume checkpoint file). Defaults to `USED_UUIDS_FILE` or `used_sfs_uuids.txt`. |
| `--fetch-batch-size <1..=10000>` | No | Message bodies fetched per PostgreSQL query (`1..=10000`). Defaults to `FETCH_BATCH_SIZE` or `1000`. |
| `--progress-batch-size <1..=100000>` | No | Alias `--batch-size`. Messages processed between stderr progress lines (`1..=100000`). Defaults to `BATCH_SIZE` or `1000`. |
| `--prefetch-batches <1..=64>` | No | Number of PostgreSQL batches prefetched concurrently (`1..=64`). Defaults to `PREFETCH_BATCHES` or `2`. |
| `--overwrite` | No | Opt in to replace an existing `--used-uuids-file` (and reset its resume checkpoint). Without `--overwrite`, an existing output file is refused with exit code `3`. |
| `--yes` | No | Skip the interactive stderr confirmation prompt when replacing an existing `--used-uuids-file` (requires `--overwrite`). |
| `--json` | No | Emit a single-line JSON report followed by a newline on stdout. |

## Environment Variables

| Variable | Required | Description |
| --- | --- | --- |
| `DATABASE_URL` | Yes | PostgreSQL connection URL. Validated against `--env` (`local` requires loopback; `dev`/`prod` require a non-loopback host, no `*.localhost` or shorthand IPv4, cross-env host guard, and `sslmode` in `require`/`verify-ca`/`verify-full`; only `sslmode` query param is allowed). |
| `SFS_DOMAIN` | No | Optional `HOST[:PORT]` fallback when `--sfs-domain` is omitted (validated strictly against `--env`). |
| `MESSAGE_IDS_FILE` | No | Fallback path when `--message-ids-file` is omitted (default: `message_ids.txt`). |
| `USED_UUIDS_FILE` | No | Fallback path when `--used-uuids-file` is omitted (default: `used_sfs_uuids.txt`). |
| `FETCH_BATCH_SIZE` | No | Fallback DB fetch batch size (`1..=10000`, default: `1000`). |
| `BATCH_SIZE` | No | Fallback progress interval (`1..=100000`, default: `1000`). |
| `PREFETCH_BATCHES` | No | Fallback concurrent prefetch count (`1..=64`, default: `2`). |
| `ENVIRONMENT` | No | If set, must agree with `--env` or startup is refused with exit code `3`. |

Ambient `PG*` variables and `LOG_SENSITIVE_BODIES` are always refused with exit
code `3`.

## Safety Guarantees

- **No hardcoded production fallback**: `--env` is required and the default SFS
  domain is derived from `service_urls::StaticFileServiceUrl::default_for_environment(env)`
  (`localhost:8100` on `local`, `static-file-service-dev.macro.com` on `dev`,
  `static-file-service.macro.com` on `prod`). Cross-environment overrides fail
  closed with exit code `3`.
- **Strictly read-only database connections**: every PostgreSQL connection is
  built from validated fields via `PgConnectOptions::new_without_pgpass()` with
  `default_transaction_read_only=on` always enabled.
- **Overwrite and symlink protection**: existing `--used-uuids-file` paths are
  refused unless `--overwrite` is passed (with interactive confirmation on a TTY
  or `--yes`). Live and dangling symlinks on artifact paths are always refused
  with exit code `3`, even when `--overwrite --yes` is set.
- **No secret or HTML leakage**: tracing is written to stderr and filtered
  strictly to `find_used_sfs_ids` targets (even under `RUST_LOG=trace`). DB
  credentials and raw email HTML bodies are never logged or echoed in errors.

## Output Files and Resume Behavior

- **`used_sfs_uuids.txt` (default)**: one unique lowercase hyphenated SFS UUID
  per line, flushed incrementally per batch.
- **`message_ids.txt` (default)**: cached list of email message IDs fetched from
  `public.email_messages`. If the file already exists, IDs are loaded from disk
  without re-running the full ID query.
- **`message_ids.processed` (derived)**: tracks processed message IDs next to
  `--message-ids-file`. Passing `--overwrite` on an existing `--used-uuids-file`
  truncates the output file and resets the checkpoint so all message IDs are
  rescanned cleanly.

## Streams and Exit Codes

- **stdout**: structured summary report (human-readable text or single-line JSON
  with `--json`). Empty on errors and refusals.
- **stderr**: interactive confirmation prompts, batch progress lines,
  `find_used_sfs_ids`-filtered tracing diagnostics, and errors.

| Exit code | Meaning |
| --- | --- |
| `0` | Success. |
| `1` | Operational failure (missing `DATABASE_URL`, invalid numeric/path config, unreadable/malformed artifact file, database connection error, or batch query/write error). |
| `2` | CLI argument usage error (`clap`). |
| `3` | Safety or confirmation refusal (ambient `ENVIRONMENT`/`PG*`/`LOG_SENSITIVE_BODIES` mismatch, invalid/cross-env `DATABASE_URL` or `--sfs-domain`/`SFS_DOMAIN`, colliding artifact paths, live/dangling symlink on output paths, existing `--used-uuids-file` without `--overwrite`, non-TTY `--overwrite` without `--yes`, or declined confirmation). |
