# convert_service

Converts uploaded Office documents (docx, xlsx, legacy formats) into Macro
documents with LibreOfficeKit, synchronously over HTTP or from SQS
(`src/process/runner.rs` receives only for free slots and drains up to the
120 s `stopTimeout` on SIGTERM).

## Gotchas

- Startup fails fast if LibreOfficeKit can't load (`smoke_test_lok`); a "code
  bug" may be a missing LOK shared library in the environment.
- `disable_cleanup`, `disable_worker` and `local_queue` features are local-dev
  only; deployed builds don't have them.
- Removing the job folder is the only disk cleanup, so each child's `TMPDIR`
  and LibreOffice profile live there. A full 20 GiB ephemeral disk looks like
  LibreOffice failing (`loadComponentFromURL returned an empty reference`)
  next to `No space left on device`; check
  `ecs.fargate.ephemeral_storage.utilized` first.
- Every concurrent conversion child needs its own LibreOffice profile; a
  shared one crashes at startup (`DeploymentException`).
- Loads use `Batch=true` (`LOK_LOAD_OPTIONS`) so damaged files fail at once
  instead of waiting on a repair dialog until timeout. A timeout logs
  `wait_sites` (the child's threads and kernel wait channels).
- Any `tracing::error!` in `process_message` counts toward the span error
  monitor; log expected outcomes below `error`.
- The queue's visibility timeout (`infra/stacks/convert-service`) must stay
  above `conversion_timeout`; messages go to the DLQ after their second
  receive (`CONVERT_MAX_RECEIVES = 2`), when a post-init LibreOffice load/save
  failure or crash best-effort marks a pending `.docx` `failed`/`damaged` for
  recognized `.docx` keys (skipping `ready`, already-failed, legacy `.doc`/other
  keys, and timeout/S3/LOK-init/full-disk/OOM/stop errors; a DB error logs and
  still DLQs).
- `/health` shares the worker's tokio runtime and the target group replaces a
  task after two timeouts: never block a runtime thread for a conversion;
  wait through `spawn_blocking`.
- Failed attempts keep the oldest-message age near ten minutes; judge backlog
  by visible messages, as the scaling policy does.
- DOCX jobs report to the job update Lambda only when `notify_job` is set; a
  producer that mints its own `job_id` must send `notify_job: false`.
- The paged docx backfill orders by `"updatedAt"` with offsets, so pages shift
  under edits: re-convert particular documents with
  `POST /internal/backfill/docx` and `{"document_ids": [...]}` (1 to 100),
  never `limit`/`offset`. Backfill env: [helpers/README.md](helpers/README.md).

## Checks

- `cargo test -p convert_service` (`SQLX_OFFLINE` unset).
