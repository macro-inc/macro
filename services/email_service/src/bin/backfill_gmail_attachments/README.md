# `backfill_gmail_attachments`

Operator CLI for planning and backfilling pending Gmail document email
attachments to Document Storage Service (DSS).

The command runs in **read-only dry-run mode by default**: without `--execute`,
it connects only to PostgreSQL with `default_transaction_read_only=on`, counts
candidate document attachments per user using the thread relevance heuristics,
and performs zero FusionAuth, Gmail, or DSS network calls and zero database
writes.

## Usage

```bash
# Dry-run preview (default: read-only Postgres query, zero FusionAuth/Gmail/DSS calls)
DATABASE_URL="postgres://user:password@127.0.0.1:5432/macrodb?sslmode=disable" \
  cargo run -p email_service --bin backfill_gmail_attachments -- \
    --env local \
    --macro-id "macro|user@example.com"

# Dry-run JSON summary using MACRO_IDS fallback
DATABASE_URL="postgres://user:password@macro-db-dev.example.com:5432/macrodb?sslmode=require" \
MACRO_IDS="macro|user1@example.com,macro|user2@example.com" \
  cargo run -p email_service --bin backfill_gmail_attachments -- \
    --env dev \
    --json

# Interactive live backfill (prompts on stderr for exact 'yes' before opening live clients)
DATABASE_URL="postgres://user:password@127.0.0.1:5432/macrodb?sslmode=disable" \
INTERNAL_AUTH_KEY="<your-internal-auth-key>" \
FUSIONAUTH_BASE_URL="http://127.0.0.1:9011" \
FUSIONAUTH_API_KEY="<your-fusionauth-api-key>" \
FUSIONAUTH_IDENTITY_PROVIDER_ID="<your-fusionauth-idp-id>" \
GMAIL_CLIENT_ID="<your-gmail-client-id>" \
GMAIL_CLIENT_SECRET="<your-gmail-client-secret>" \
  cargo run -p email_service --bin backfill_gmail_attachments -- \
    --env local \
    --macro-id "macro|user@example.com" \
    --execute

# Unattended live backfill with JSON summary on stdout
DATABASE_URL="postgres://user:password@macro-db-dev.example.com:5432/macrodb?sslmode=require" \
INTERNAL_AUTH_KEY="<your-internal-auth-key>" \
FUSIONAUTH_BASE_URL="https://auth-dev.example.com" \
FUSIONAUTH_API_KEY="<your-fusionauth-api-key>" \
FUSIONAUTH_IDENTITY_PROVIDER_ID="<your-fusionauth-idp-id>" \
GMAIL_CLIENT_ID="<your-gmail-client-id>" \
GMAIL_CLIENT_SECRET="<your-gmail-client-secret>" \
  cargo run -p email_service --bin backfill_gmail_attachments -- \
    --env dev \
    --macro-id "macro|user@example.com" \
    --upload-concurrency 10 \
    --execute --yes --json
```

## Options

| Flag | Required | Description |
| --- | --- | --- |
| `--env <local\|dev\|prod>` | Yes | Target environment. Refuses startup if ambient `ENVIRONMENT` disagrees. |
| `--macro-id <MACRO_USER_ID>` | No* | Repeatable or comma-separated `macro\|<email>` user IDs. Falls back to `MACRO_IDS` when omitted; rejects empty lists. |
| `--dss-url <URL>` | No | Override Document Storage Service base URL (validated against `--env`). Defaults to `service_urls::DocumentStorageServiceUrl::default_for_environment(env)` (or validated `DSS_URL` / `OVERRIDE_DOCUMENT_STORAGE_SERVICE_URL`). |
| `--fusionauth-base-url <URL>` | No* | FusionAuth base URL (falls back to `FUSIONAUTH_BASE_URL`). Validated against `--env` whenever provided; required with `--execute`. |
| `--upload-concurrency <1..=100>` | No | Concurrent attachment uploads per user (`1..=100`). Defaults to `UPLOAD_CONCURRENCY` or `10`. |
| `--execute` | No | Download pending attachments from Gmail and upload them to DSS. Without `--execute`, runs read-only dry-run planning. |
| `--yes` | No | Skip the interactive stderr confirmation prompt (requires `--execute`). |
| `--json` | No | Emit a single-line JSON summary report followed by a newline on stdout. |

## Environment Variables

| Variable | Required | Description |
| --- | --- | --- |
| `DATABASE_URL` | Yes | PostgreSQL connection URL. Validated against `--env` (`local` requires loopback; `dev`/`prod` require a non-loopback host, no `*.localhost` or shorthand IPv4, cross-env host guard, and `sslmode` in `require`/`verify-ca`/`verify-full`). |
| `MACRO_IDS` | When `--macro-id` omitted | Comma-separated `macro\|<email>` user IDs. |
| `DSS_URL` | No | Optional DSS base URL override (validated against `--env`). |
| `OVERRIDE_DOCUMENT_STORAGE_SERVICE_URL` | No | Standard `service_urls` override (always validated against `--env`; fails if cross-env or if it conflicts with `DSS_URL`). |
| `FUSIONAUTH_BASE_URL` | `--execute` (or `--fusionauth-base-url`) | FusionAuth base URL (validated against `--env` whenever set: loopback `http(s)://` on `local`, non-loopback `https://` without cross-env host mismatch on `dev`/`prod`, no userinfo/query/fragment). |
| `UPLOAD_CONCURRENCY` | No | Fallback per-user upload concurrency (`1..=100`, default: `10`). |
| `INTERNAL_AUTH_KEY` | `--execute` | Internal auth key sent as `x-document-storage-service-auth-key` to DSS. Validated whenever set and redacted from all logs and errors. |
| `FUSIONAUTH_API_KEY` | `--execute` | FusionAuth API key sent as `Authorization`. Validated whenever set and redacted from all logs and errors. |
| `FUSIONAUTH_IDENTITY_PROVIDER_ID` | `--execute` | FusionAuth Google identity provider ID. Validated whenever set and redacted from all logs and errors. |
| `GMAIL_CLIENT_ID` | `--execute` | Google OAuth2 client ID. Validated whenever set and redacted from all logs and errors. |
| `GMAIL_CLIENT_SECRET` | `--execute` | Google OAuth2 client secret. Validated whenever set and redacted from all logs and errors. |
| `ENVIRONMENT` | No | If set, must agree with `--env` or startup is refused with exit code `3`. |

Ambient `PG*` variables, `LOG_SENSITIVE_BODIES`, and unvalidated Google/Gmail
URL overrides (`OVERRIDE_GMAIL_API_URL`, `OVERRIDE_GOOGLE_OAUTH_TOKEN_URL`,
`OVERRIDE_GOOGLE_PEOPLE_API_URL`, `OVERRIDE_GOOGLE_OAUTH_CERTS_URL`) are always
refused with exit code `3`.

## Safety and Execution Behavior

1. **Dry-run by default**: without `--execute`, PostgreSQL sessions run with
   `default_transaction_read_only=on`, FusionAuth/Gmail/DSS secrets are not
   required (though any provided URLs and secrets are still validated), and no
   external HTTP requests or database writes occur.
2. **Interactive confirmation gate**: `--execute` without `--yes` requires an
   interactive TTY on stdin and stderr, prints the resolved environment,
   sanitized database (`host:port/db`), DSS URL, FusionAuth URL, user count
   (`<N> macro IDs`), and upload concurrency to stderr, and requires exact
   `yes` + newline before opening any live clients (failing closed on EOF,
   non-TTY, or refusal with exit code `3`).
3. **Per-user Gmail -> DSS backfill**:
   - Users with zero candidate attachments skip FusionAuth/Gmail/DSS calls.
   - Attachments already linked in DSS (`document_email`) are skipped before
     downloading from Gmail.
   - Pending document attachments are downloaded from Gmail, hashed with
     SHA-256, registered with DSS (`POST /internal/documents`, `skipHistory: true`)
     without following HTTP redirects, and uploaded to the returned presigned
     storage URL using a separate redirect-disabled, proxy-disabled client
     without internal auth headers.
   - Gmail HTTP `400`, `404`, and `500` responses, unsupported file extensions,
     missing filenames, and deleted attachments (`EMAIL_ATTACHMENT_NOT_FOUND`)
     are recorded as skipped attachments and processing continues; all other
     attachment or user errors are recorded as failures without panicking and
     return exit code `1`.

## Streams and Exit Codes

- **stdout**: structured summary report (human-readable text or single-line JSON
  with `--json`). Empty on startup errors, connection errors, and refusals.
- **stderr**: interactive confirmation prompts, tracing diagnostics (filtered
  strictly to `backfill_gmail_attachments`), and errors. Never echoes database
  passwords, API keys, OAuth client/access/refresh tokens, presigned storage
  URLs, attachment filenames, or raw email addresses/macro IDs.

| Exit code | Meaning |
| --- | --- |
| `0` | Success (dry-run or execute completed with zero failed users or failed attachments). |
| `1` | Operational or partial failure (missing/invalid config, database connection error, or one or more failed users/attachments). |
| `2` | CLI argument usage error (`clap`). |
| `3` | Safety or confirmation refusal (ambient `ENVIRONMENT`/`PG*`/`LOG_SENSITIVE_BODIES`/`OVERRIDE_DOCUMENT_STORAGE_SERVICE_URL` mismatch, invalid/cross-env URLs or secrets, non-TTY `--execute` without `--yes`, or declined confirmation). |
