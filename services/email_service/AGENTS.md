# email_service

The service behind the gateway's `/email` prefix: the email API and the SQS
workers (`pubsub_workers`: sync, backfill, label writes, link management,
attachments, CRM). Policy lives in `crates/email`; see the
[architecture](../../docs/architecture/email-backend.md).

## Checks

- `cargo test -p email_service` (`label_write_sim` needs Redis at `REDIS_URI`);
  races: the ignored `randomized_shard_*` tests and their `SIM_*` knobs.
- `just check` here; boundary rules also run the
  [ast-grep tests](../../docs/development/style-guide.md#email-backend-boundary-checks).

## Gotchas

- Every Gmail and Graph call takes a request-gate permit. Gates fail closed;
  consumers requeue a refused message, never drop it.
- Inbox sync and link-manager maintenance use `RateBudget::Sync`: the live
  window, refused at once, one slot fewer than live so the owner's writes find
  one (the last slot once Gmail's learned cap is 1). Refused `Live`/`Sync`
  log at INFO (`link_id`, `origin`, `retry_after_ms`); backfill and
  `LiveQueued` at DEBUG.
- gmail_ops sends refused or unserved writes to the retry queue after
  `retry_after` plus a doubling half-jittered backoff, a minute at most
  (`error_policy::retry_delay`; attempt = `ApproximateReceiveCount`, ~70 min
  to the DLQ). Spans record `retry.attempt`, `retry.delay_ms`, `retry_reason`
  and `queue`.
- INBOX, TRASH and SPAM sends log `Gmail folder label write sent` with
  `newer_folder_write`: nothing orders writes on different labels.
- Backfill writes hold `BackfillWriteSlot::hold`; live sync takes none. A
  backfilled thread commits once; nothing after it may request a retry.
- `GMAIL_LABEL_WRITE_BATCHES_ENABLED` (also in DSS) turns on only after every
  worker decodes batches; off and drain gmail-ops before a rollback.
- Label write markers last 12 h, past a redelivery; test new write/sync races
  in `label_write_sim`. `link_manager` takes one message at a time.
- `/email/init` answers a lock timeout 503, never 409 (a sharing conflict to
  old clients). Outlook monitors read `run_health` and `outlook.*` spans.
- No secrets or addresses in errors or spans (`without_url()`, an S3 body's
  `<Code>`, `link_id`); remote images only via `public_http.rs`.
- Program runs read sign-in emails redacted (`rewrite_program_json`).
- `AttachmentDeleted`: a newer draft revision owns the rows; skip it.
- Local debug workers run on 2 MiB stacks: pass Gmail calls as a `BoxFuture`.
- `POST /internal/admin/mail` runs the control plane's `mail` (harness only).
- Without `POSTHOG_API_KEY` Outlook flags read off and agent mailboxes answer
  `not_an_agent`. `gmail_emulator` needs every `OVERRIDE_*` it lists, with
  `OVERRIDE_GOOGLE_OAUTH_TOKEN_INFO_URL`, or calendar sync never starts.

[IMAP host integration](../../docs/architecture/imap-engine.md#host-integration) (in process), [Outlook sync](../../docs/runbooks/outlook-sync.md),
[folder re-import](../../docs/runbooks/outlook-folder-reimport.md)

## CRM population

- `pubsub::crm_population` consumes `EmailCrmPopulationQueue` separately from
  backfill, using its own pool (one connection per worker,
  `application_name=email-crm-population`). `CRM_POPULATION_QUEUE_WORKERS`
  defaults to 2 per task. Six fleet slots bound active population work; each
  team's four slots are tried once, never waited for.
- FIFO groups serialize a mailbox while visibility holds. Team refusal hides
  the message for 5 s doubling to 1 h. Storage failures back off from 30 s to
  15 min and stop after six attempts; history pages and missing pending entries
  use 30 deliveries. The durable outbox republishes unfinished history pages.
- `util::redis::crm_population` merges hints per mailbox, address and
  `live_mail`. Requests during a run hand off to one new claim; failed sends
  restore the current claim. Claims idle for an hour can be reclaimed.
- Backfill forwards old contact and policy messages without database reads or
  slots. Thread imports request before the write and again after commit; the
  latter failure is logged, never retried as a thread import.
- `pubsub::util::keep_invisible` renews visibility every 20 s alongside work,
  bounding each request to 10 s. Do not cancel population on heartbeat failure:
  cancellation between Redis claim handoff and SQS send can strand requests
  for an hour. Redelivery may duplicate work; claim checks keep settlement safe.
