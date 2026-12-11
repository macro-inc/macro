# Outlook unlisted mail recheck

How to run `recheck_outlook_unlisted_mail`
(`services/email_service/src/bin/recheck_outlook_unlisted_mail`), a one-time
cleanup of Outlook mail deleted for good before discovery read the
Recoverable Items folders (`enable-outlook-recoverable-items`, see
[Outlook sync](outlook-sync.md)).

Before that switch, a message read from a folder under Recoverable Items was
stored as mail in a folder the catalog does not list, which Mail shows in
Archived and All mail. The switch settles such a message the next time
something reads it, but nothing reads the copies stored earlier. This command
has the sync workers read each stored Outlook message in a folder the catalog
does not list. A read that finds it under Recoverable Items, or not at all,
settles it as gone (`@outlook.outcome:deleted_for_good` or `absent`). Mail
Graph finds anywhere else stays, stored in the folder the read found it in.

It has run on dev (2026-12-11) on one mailbox with four copies staged as the
switch-off read stored them: the dry run counted 3 in Recoverable Items and 1
elsewhere; the run queued them in one batch and settled 2, found 2 and
abandoned none in 11 seconds; a rerun found the mailbox `clean`. It has not
run on prod. A production run needs the product owner's approval.

## Before running

- The release with the switch is deployed and `enable-outlook-recoverable-items`
  is on for the environment.
- Catalog discovery has run since, so each mailbox has recorded its
  Recoverable Items folders. It runs every 5 minutes; a mailbox that has not
  is reported `undiscovered` and left alone.
- `OUTLOOK_SYNC_ENABLED` is on and `OUTLOOK_IMPORTS_PAUSED` is off for the
  email-service pubsub workers.
- Note the time, for reading the worker spans afterwards.

## Running it

Select `local`, `dev` or `prod` explicitly, and either `--link-id <uuid>`
(repeatable or comma-separated) or `--all-links` (every Outlook link, oldest
connection first). The default counts on a read-only session and writes
nothing; `--execute` queues after the operator types `yes` at the terminal, or
with `--yes` for an unattended run.

Dev and prod read the deployment's account-scoped MacroDB secret in
`us-east-1` and verify the RDS primary with the bundled CA, as
[the shown-inline backfill](email-attachment-shown-inline-backfill.md) does;
unset `DATABASE_URL`, `PG*`, `LOCAL_AWS_URL`, `AWS_ENDPOINT_URL*` and
`LOG_SENSITIVE_BODIES` first. `local` reads `DATABASE_URL` and refuses any host
but loopback. From inside the VPC:

```sh
cargo run --release -p email_service --bin recheck_outlook_unlisted_mail -- --env dev --all-links
cargo run --release -p email_service --bin recheck_outlook_unlisted_mail -- --env dev --all-links --execute
```

From outside the VPC, forward a local port to the primary through Session
Manager and run the binary under `bwrap` with a hosts file that maps the RDS
hostname to loopback, so the certificate is still verified against that name.
With `--tunnel-port`, the run stops before connecting unless the hostname
resolves only to loopback.

```sh
env=dev   # prod waits for its approval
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
cargo build --release -p email_service --bin recheck_outlook_unlisted_mail
hosts=$(mktemp)
{ cat /etc/hosts; printf '127.0.0.1 %s\n' "$host"; } > "$hosts"
run() {
  bwrap --dev-bind / / --ro-bind "$hosts" /etc/hosts -- \
    target/release/recheck_outlook_unlisted_mail --env "$env" --tunnel-port "$port" "$@"
}
run --all-links --json 2> "recheck-$env-dry-run.log"
run --all-links --concurrency 4 --execute --yes 2> >(tee "recheck-$env.log" >&2)
```

The prompt needs stderr on a terminal, so a run that keeps its log passes
`--yes`: check the dry run's "starting outlook unlisted recheck" line names
the intended deployment and primary first.

`aws ssm start-session` needs the Session Manager plugin
(`nix shell nixpkgs#ssm-session-manager-plugin`). Session Manager ends a port
forward that carries no traffic for about 20 minutes; a run checks every 10
seconds, so it stays open while the run lasts. Close the session when the run
ends.

## What it does

For each link, in order and `--concurrency` links at a time (default 1, at
most 10):

1. Skips the link unless it is Outlook, syncing, authorized and available
   (`not_outlook`, `inactive`), has a complete catalog with its Recoverable
   Items folders recorded (`undiscovered`), and has no import running or
   queued (`importing`).
2. Reads its candidates: messages not marked gone whose folder the catalog does
   not list (folders come from `email_messages_provider_folder`), those in a
   recorded Recoverable Items folder first. None: `clean`. A dry run stops
   here: `planned`.
3. Queues them `--batch-size` at a time (default 200, at most 1000) as import
   work in `email_message_reconciliation`, in one short transaction that locks
   the link and checks it is still this sync generation, and leaves out any
   message settled, moved into a listed folder or deleted since step 2.
4. Waits, reading the batch's queue rows every 10 seconds, until no message of
   the batch is queued, then queues the next. A link that is reconnected,
   paused, loses authorization or becomes unavailable ends `interrupted` (or
   `changed` if no batch was queued yet).

The workers claim import work after live work, and every read takes the
mailbox's Microsoft request gate, so a recheck never runs ahead of new mail or
past the mailbox's Graph limits. A message settled as gone costs one request,
one Graph still finds about two (the message and its attachments). A message
the workers give up on after repeated failures is parked (`abandoned`); a
rerun reads it again.

Sessions set `lock_timeout = 2s` and `statement_timeout = 60s`; a dry run's
are read-only.

## Output

Stdout carries the report: links by outcome, then totals: `recoverable` and
`other` (candidates in and outside a recorded Recoverable Items folder),
`batches`, `queued`, `settled` (marked gone), `found` (still in the mailbox,
stored again in the folder Graph reports) and `abandoned`. `--json` prints it as one document. A link that
fails is listed with the `--link-id` to rerun it; the run goes on with the
rest.

| Outcome | Meaning |
| --- | --- |
| `not_outlook` | Not an Outlook link, or no such link. |
| `inactive` | Not syncing, needs reauthorization, or its mailbox is unavailable. |
| `undiscovered` | No complete catalog with Recoverable Items recorded yet: rerun later. |
| `importing` | An import is running or queued, such as an earlier run's batch: rerun later. |
| `clean` | Nothing stored in an unlisted folder. |
| `planned` | Dry run: candidates counted. |
| `rechecked` | Every batch finished. |
| `changed` | The link changed before its first batch. |
| `interrupted` | The link changed while a batch waited. |

Exit statuses are 0 when every link was visited, 1 when one failed or the
run could not start, 2 for invalid arguments, and 3 for a refused target or
confirmation.

## Tracing

Stderr carries one `outlook.unlisted_recheck.link` span per mailbox
(`mailbox.link_id`, candidate counts, `outlook.recheck_outcome`) and one
`outlook.unlisted_recheck.batch` span per batch (`outlook.recheck_batch`,
`outlook.recheck_queued`, `settled`, `found`, `abandoned`), with their
durations, and a log line when each batch and link ends and every minute a
batch waits. Keep that log: the run's spans are not exported, and its counts,
read from the database, are the record of what each batch did.

The workers' reads are ordinary reconcile spans in Datadog, one trace each:
`service:email-service env:<env> resource_name:outlook.sync.reconcile
@mailbox.link_id:<id> @outlook.is_import:true` over the run's window, with
`@outlook.outcome:deleted_for_good` or `absent` for settled mail. Datadog
keeps a sample of these spans, not all of them, so a given read may not be
searchable.

## Rerunning

A rerun is safe at any point. Settled mail is no longer a candidate, a link
with queued import work is skipped until it drains, and a message queued
again only bumps its queue row. Mail Graph finds in a folder the catalog
lists is no longer a candidate; mail it finds in a folder discovery has not
listed yet is read again on each run without changing anything. After a run, a dry run reports what is left:
mail Graph found elsewhere, abandoned reads, and links that were skipped.
