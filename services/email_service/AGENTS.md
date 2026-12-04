# email_service

## What it is

Email: the service behind the gateway's `/email` prefix. It serves the email
API (send, schedule, drafts, invitations, agent mailboxes) and runs the queue
and sync workers (`pubsub_workers`): Gmail and Outlook sync, backfill, label
writes, link management, attachments and CRM population.

## Start here

- `src/main.rs`, `src/api.rs`, `src/api/context.rs`: entrypoint and HTTP surface.
- `src/composition/api.rs`, `src/composition/workers.rs`: service wiring.
- `src/pubsub/`: SQS workers, one module per queue; each `worker::context`
  builds its domain service and receive/ack handle.
- `src/mailbox_sync_worker.rs`: Outlook sync loops and `run_health`.
- `src/composition/agent_mailboxes.rs`: agent teammates' own mailboxes.

## Scope

- Owns: email HTTP routes, queue consumers, Outlook loops, `src/bin/` one-offs.
- Not here: use-case policy → `crates/email` domain; calendar sync →
  `services/calendar_service`; cron triggers → `email_*_handler` services.

## Recipes

- Add a route: `src/api/email.rs` (or a sibling) → `src/api/context.rs` →
  `src/api/swagger.rs`.
- Add a consumer: a module under `src/pubsub/` → `src/pubsub/mod.rs` →
  `src/bin/pubsub_workers`.

## Checks

- `cargo test -p email_service` (`label_write_sim` also needs Redis at
  `REDIS_URI`, default `redis://127.0.0.1:6379`).
- Label-write races: the ignored `randomized_shard_*` tests; see
  `src/pubsub/label_write_sim/sim/test.rs` for the `SIM_*` knobs.
- `just check` here (offline `cargo check`); boundary rule changes also run the
  [ast-grep tests](../../docs/development/style-guide.md#email-backend-boundary-checks).
- Local SQS: `just create-localstack` and `just create-queues`.

## Gotchas

- Every Gmail call takes a `RedisGmailRequestGate` permit
  (`src/outbound/email_api/gmail_gate.rs`), every Graph call a
  `RedisMicrosoftRequestGate` one. Gates fail closed; consumers requeue a
  rate-limited message, never drop it.
- Bulk backfill writes hold a fleet-wide slot through `BackfillWriteSlot::hold`
  (`src/util/redis/backfill_write_slots.rs`); live sync takes none.
- A backfilled thread commits in one transaction; after the commit nothing may
  request a retry, because the retry would find the thread and skip it.
- `GMAIL_LABEL_WRITE_BATCHES_ENABLED` (here and in `document_storage_service`)
  turns on only after every worker decodes batches; turn it off and drain the
  gmail-ops queues before rolling workers back.
- Label write markers (`email_gmail_pending_label_writes`) expire after 12 h,
  which must outlast a gmail-ops redelivery. Test new write/sync races in
  `src/pubsub/label_write_sim`.
- `link_manager` receives one message at a time; a bigger batch purges a
  mailbox twice when messages queued behind a long purge are redelivered.
- `/email/init` answers a lock timeout 503, never 409: old clients read any 409
  as a sharing conflict. Every 409 is a coded `InitConflictResponse` variant.
- Outlook monitors in `infra/stacks/monitoring` read `run_health` fields and
  `outlook.*` span names; rename them only together.
- Errors and spans stay free of secrets and addresses: strip reqwest errors with
  `without_url()` (presigned URLs), keep only an S3 body's `<Code>`, record
  `link_id` instead of addresses.
- Fetch remote images only through
  `src/util/process_pre_insert/sfs_map/public_http.rs`, which refuses private
  addresses.
- A program run reads Macro's sign-in emails redacted (`rewrite_program_json`).
- `UploadAttachmentError::AttachmentDeleted` means a newer draft revision owns
  the rows: skip it, no retry.
- Local debug workers run on 2 MiB stacks: pass Gmail calls as a `BoxFuture`.
- Outlook flags, agent mailboxes and `contacts-list-writes` read PostHog;
  without `POSTHOG_API_KEY` they read off and agent mailboxes answer
  `not_an_agent`.
- To use `crates/gmail_emulator`, set every `OVERRIDE_*` its AGENTS.md lists,
  including `OVERRIDE_GOOGLE_OAUTH_TOKEN_INFO_URL`, or calendar sync never starts.

## Related

- Docs: [email backend architecture](../../docs/architecture/email-backend.md),
  [Outlook sync runbook](../../docs/runbooks/outlook-sync.md),
  [folder re-import](../../docs/runbooks/outlook-folder-reimport.md)
- Rules: `.agents/rules/config-and-service-urls.md` · Skill: `new-service`
