# Email attachment shown-inline backfill

`email_attachments.shown_inline` records whether an attachment's message shows
it inline through a `cid:` image, by the email thread's own rule
(`crates/email/email_utils/src/inline_images.rs`). CRM Files leaves those
attachments out; NULL counts as not inline. Messages stored, and attachments
imported as documents, after the column shipped get a value as they arrive.
This backfill fills the attachments already linked to a document before then,
and those `backfill_gmail_attachments` links later, which skip the
import-time fill: run it after that backfill too.

It has not been run on dev or prod. A production run needs the product
owner's approval.

```sh
cargo run -p email_service --bin backfill_shown_inline -- --env dev --json
cargo run -p email_service --bin backfill_shown_inline -- --env dev --execute
```

Select `local`, `dev` or `prod` explicitly. Dev and prod read the deployment's
account-scoped MacroDB secret in `us-east-1` and verify the RDS primary with
the bundled CA; unset `DATABASE_URL`, `PG*`, `LOCAL_AWS_URL`,
`AWS_ENDPOINT_URL*` and `LOG_SENSITIVE_BODIES` first. `local` reads
`DATABASE_URL` and refuses any host but loopback.

## What it touches

It walks `document_email` in attachment id order
(`idx_document_email_attachment_id`), `--batch-size` attachments a page
(default 200, at most 1000). A page's pending attachments are those with a
Content-ID and a NULL value: an attachment without a Content-ID can never be
shown inline, and NULL already lists it. Each page with pending rows is one
transaction that locks them `FOR UPDATE SKIP LOCKED`, reads their messages'
stored bodies, and writes one `UPDATE`. A row another transaction holds or
filled first is left as it is. The session sets `lock_timeout = 2s` and
`statement_timeout = 60s`. No row with a value is ever rewritten, so a rerun
only fills what is still empty.

On dev, 3,867 of 16,581 linked attachments are pending (2026-12-10).

## Running it

The default previews on a read-only connection and counts pending rows.
`--execute` writes after the operator types `yes` at the terminal, or with
`--yes` for an unattended run. `--max-batches <n>` stops after `n` pages;
`--after <uuid>` resumes after the summary's `next_after`.

Stdout carries the summary: `mode`, `batches`, `scanned`, `pending`, `filled`,
`skipped` (pending rows held or filled elsewhere), `complete` and
`next_after`; `--json` prints it as one document and a newline. Stderr carries
per-page progress and the prompt. A failed page stops the run and reports the
last committed page as `next_after`.

Exit statuses are 0 for success or help, 1 for a failed page, 2 for invalid
arguments, and 3 for a refused target or confirmation.
