# Orphaned email attachment scan

```sh
enqueue_orphaned_email_attachments --env dev --state-file /tmp/orphans-dev-preview.json --json
enqueue_orphaned_email_attachments --env dev --apply --state-file /tmp/orphans-dev-apply.json
```

Select `dev` or `prod` explicitly. The corresponding family Just recipes
select the environment in their names. The command reads the selected
deployment's account-scoped MacroDB secret in `us-east-1` and verifies the RDS
primary with the bundled CA. The queue is the
`released_email_attachment_documents` table in that database. The scan wakes
the drain through the same database. Unset `DATABASE_URL`, `PG*`,
`LOCAL_AWS_URL`, `AWS_ENDPOINT_URL*`, `LOG_SENSITIVE_BODIES`, and queue URL
overrides before running the command.

The default scans the property rows with a read-only database connection and
writes progress to the local state file. Preview production before applying,
after the drain and bounded trash expiry ship. The production Just preview
recipe asks for `prod dry run` before starting the scan. `--apply` queues
orphans, and the drain moves unadopted ones to Trash. Apply requires stdin
and stderr terminals and an affirmative response (`y` in dev or
`prod enqueue orphans` in prod). For unattended applies pass both `--apply`
and `--yes`. The command prints the resolved target to stderr before applying.

Use a separate state file per deployment and mode. A rerun resumes after the
saved cursor. `--after <entity-id>` restarts after that ID with fresh counts.
For a legacy checkpoint without a deployment, verify its origin and use
its cursor with `--after` and a new state file. Use an existing parent
directory and a regular file or a path that does not yet exist. The CLI
reserves the `.lock` suffix for its sidecar. Leave the sidecar in place while
the scan runs.

Stdout carries the scan summary. With `--json`, it is one document followed
by a newline, with `apply` (boolean), `after` (string or null), `pages`
(integer), `finished` (boolean), and `counts` (object of integer totals):

- Scan totals include `source_not_from_import` and `orphans`.
- Orphan causes include `mailbox_gone`, `mailbox_recreated`, `thread_gone`,
  `message_gone`, and `attachment_replaced`.
- Preview totals include `would_trash`, `would_keep_adopted`,
  `would_keep_in_trash`, and `would_skip`.
- Apply totals include `enqueued` and `already_queued`.

A scan that stops mid-run reports its last saved progress. If it fails before
the scan starts, stdout is empty. Stderr carries diagnostics and the prompt.
Exit statuses are 0 for success or help, 1 for operational failure, 2 for
invalid arguments, and 3 for refused preflight, checkpoint, or confirmation.
