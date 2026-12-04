# convert_service

## What it is

Converts uploaded Office documents (docx, xlsx, legacy Office formats) into
Macro documents with LibreOfficeKit, synchronously over HTTP or from SQS.

## Start here

- `src/process/convert.rs` + `src/process/runner.rs`: the conversion pipeline
  and the SQS worker loop (`QUEUE_MAX_MESSAGES` conversions at once, receiving
  only for free slots; on SIGTERM it stops receiving and drains up to the 120 s
  `stopTimeout`).
- `src/api/convert.rs`: the synchronous HTTP endpoint.
- `src/api/backfill.rs` + `helpers/backfill.ts`: re-converting existing
  documents; `src/docx_files.rs` reads them.
- `src/main.rs`: `smoke_test_lok` checks LibreOfficeKit loads before serving.

## Recipes

- Change conversion behavior: `src/process/convert.rs` → `src/process/test.rs`.
- Backfill: `helpers/backfill.ts` (`bun backfill`; env in
  [helpers/README.md](helpers/README.md)). Re-convert particular documents with
  `POST /internal/backfill/docx` and `{"document_ids": [...]}` (1 to 100).
- Load-test: `artillery run artillery.yml` in `load-test/`.

## Checks

- `cargo test -p convert_service` (`SQLX_OFFLINE` unset).

## Gotchas

- Startup fails fast if LibreOfficeKit can't load; a "code bug" may be a missing
  LOK shared library in the environment.
- `disable_cleanup`, `disable_worker` and `local_queue` features are local-dev
  only; don't assume deployed builds have them.
- Removing the job folder is the only disk cleanup, so each child's `TMPDIR` and
  LibreOffice profile live there. A full 20 GiB ephemeral disk looks like
  LibreOffice failing (`loadComponentFromURL returned an empty reference`) next
  to `No space left on device`; check
  `ecs.fargate.ephemeral_storage.utilized` first.
- Every concurrent conversion child needs its own LibreOffice profile; a shared
  one crashes at startup (`DeploymentException`).
- Loads use `Batch=true` (`LOK_LOAD_OPTIONS`) so damaged files fail at once
  instead of waiting on a repair dialog until timeout.
- A timeout logs `wait_sites` (the child's threads and kernel wait channels) so
  a hang shows which step it stopped in.
- Any `tracing::error!` in `process_message` counts toward the span error
  monitor; log expected outcomes below `error`.
- The queue's visibility timeout (`infra/stacks/convert-service`) must stay
  above `conversion_timeout`; messages go to the DLQ after their second receive.
- `/health` shares the worker's tokio runtime and the target group replaces a
  task after two timeouts: never block a runtime thread for a conversion; wait
  through `spawn_blocking`.
- Failed attempts keep the oldest-message age near ten minutes; judge backlog by
  visible messages, as the scaling policy does.
- DOCX jobs report to the job update Lambda only when `notify_job` is set
  (`job_update` in `src/process/convert.rs`); a producer that mints its own
  `job_id` must send `notify_job: false`.
- The paged docx backfill orders by `"updatedAt"` with offsets, so pages shift
  under edits: target particular documents with `document_ids`, never
  `limit`/`offset`.

## Related

- [helpers/README.md](helpers/README.md) ·
  Rules: `.agents/rules/config-and-service-urls.md`
