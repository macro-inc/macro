# Email attachment shown-inline backfill

`email_attachments.shown_inline` records whether an attachment's message shows
it inline through a `cid:` image, by the email thread's own rule
(`crates/email/email_utils/src/inline_images.rs`). CRM Files leaves those
attachments out; NULL counts as not inline. Messages stored, and attachments
imported as documents, after the column shipped get a value as they arrive.
This backfill fills the attachments already linked to a document before then,
and those `backfill_gmail_attachments` links later, which skip the
import-time fill: run it after that backfill too.

It ran on dev on 2026-12-10 and has not run on prod. A production run needs
the product owner's approval. From inside the VPC:

```sh
cargo run -p email_service --bin backfill_shown_inline -- --env dev --json
cargo run -p email_service --bin backfill_shown_inline -- --env dev --execute
```

Select `local`, `dev` or `prod` explicitly. Dev and prod read the deployment's
account-scoped MacroDB secret in `us-east-1` and verify the RDS primary with
the bundled CA; unset `DATABASE_URL`, `PG*`, `LOCAL_AWS_URL`,
`AWS_ENDPOINT_URL*` and `LOG_SENSITIVE_BODIES` first. `local` reads
`DATABASE_URL` and refuses any host but loopback.

## From outside the VPC

The dev and prod primaries do not accept connections from outside the VPC.
Forward a local port to the selected primary through Session Manager and pass
it as `--tunnel-port`. The run still reads the selected deployment's secret,
logs in with its credentials and verifies the certificate against the RDS
hostname, so that name must point at the forward for this one process: run
the CLI under `bwrap` with a hosts file mapping it to `127.0.0.1`. No root is
needed and nothing outside the process changes; the local Postgres on 5432 is
not involved. With `--tunnel-port`, the run stops before connecting unless
the hostname resolves only to loopback. The confirmation names the deployment,
the primary and the tunnel it goes through.

```sh
env=dev   # or prod, which waits for its approval
instance=$(aws ec2 describe-instances --region us-east-1 \
  --filters Name=tag:Name,Values=gab-opensearch-tunnel Name=instance-state-name,Values=running \
  --query 'Reservations[0].Instances[0].InstanceId' --output text)
host=$(aws rds describe-db-instances --region us-east-1 \
  --db-instance-identifier "macro-db-$env" \
  --query 'DBInstances[0].Endpoint.Address' --output text)
port=18474   # any free local port: check `ss -ltn` first
aws ssm start-session --region us-east-1 --target "$instance" \
  --document-name AWS-StartPortForwardingSessionToRemoteHost \
  --parameters "{\"host\":[\"$host\"],\"portNumber\":[\"5432\"],\"localPortNumber\":[\"$port\"]}"

# in another shell, with the same env, host and port:
cargo build -p email_service --bin backfill_shown_inline
hosts=$(mktemp)
{ cat /etc/hosts; printf '127.0.0.1 %s\n' "$host"; } > "$hosts"
run() {
  bwrap --dev-bind / / --ro-bind "$hosts" /etc/hosts -- \
    target/debug/backfill_shown_inline --env "$env" --tunnel-port "$port" "$@"
}
run --json
run --execute
```

`aws ssm start-session` needs the Session Manager plugin
(`nix shell nixpkgs#ssm-session-manager-plugin`). Session Manager ends a port
forward that carries no traffic for about 20 minutes, so open it just before
the run, and open it again if a run fails with "connection refused". Close the
session when the run ends.

## What it touches

It walks `document_email` in attachment id order
(`idx_document_email_attachment_id`), `--batch-size` attachments a page
(default 200, at most 1000). A page's pending attachments are those with a
Content-ID and a NULL value: an attachment without a Content-ID can never be
shown inline, and NULL already lists it. Each page with pending rows is one
transaction that locks them `FOR NO KEY UPDATE SKIP LOCKED`, which leaves new
document links free to reference them, reads their messages' stored bodies,
and writes one `UPDATE`. A row another transaction holds or filled first is
left as it is. The session sets `lock_timeout = 2s` and
`statement_timeout = 60s`. No row with a value is ever rewritten, so a rerun
only fills what is still empty.

On dev (2026-12-10), the preview scanned 16,586 linked attachments in 83
pages and found 3,870 pending. The run filled all of them, 4 as inline, and
skipped none; a second preview found none pending.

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
