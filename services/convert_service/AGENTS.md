# convert_service

## What it is

Documents feature: converts uploaded Office documents (docx/xlsx/legacy
Office formats) into Macro documents using LibreOfficeKit, triggered
synchronously via HTTP or asynchronously via SQS.

## Start here

- `src/process/convert.rs` + `src/process/runner.rs`: the LibreOfficeKit
  conversion pipeline and the SQS-driven worker loop. The loop runs
  `QUEUE_MAX_MESSAGES` conversions at once and receives only for its free
  slots, so a slow conversion holds one slot, not the next receive. On
  SIGTERM it stops receiving, returns the messages of a receive still in
  flight to the queue, and `main` waits for the running conversions, up to
  the container's `stopTimeout` (120 s, Fargate's ceiling). A legacy upgrade
  started just before the stop can run past it (its own timeout is 120 s)
  and is cut off; its message waits out the visibility timeout.
- `src/api/convert.rs`: the synchronous HTTP conversion endpoint.
- `src/api/backfill.rs` + `helpers/backfill.ts`: backfilling existing documents
  through conversion (bun script, hits the deployed gateway endpoint);
  `src/docx_files.rs` reads the documents it converts.
- `src/main.rs`: `smoke_test_lok` — forks a child process at startup to verify
  LibreOfficeKit's shared libraries load before accepting traffic.

## Scope

- Owns: office-document-to-Macro conversion and its worker/backfill paths.

## Recipes

- Change conversion behavior: `src/process/convert.rs` → `src/process/test.rs`.
- Backfill existing documents: `helpers/backfill.ts` (`bun backfill`, needs
  `BASE_URL`/`INTERNAL_API_KEY`/`LIMIT`/`OFFSET` — see `helpers/README.md`).
- Convert particular documents again: `POST /internal/backfill/docx` with
  `{"document_ids": [...]}` (1 to 100); see `helpers/README.md`.
- Load-test: `load-test/artillery.yml` (`artillery run artillery.yml`).

## Checks

- `cargo test -p convert_service` (`SQLX_OFFLINE` unset).

## Gotchas

- Startup fails fast if LibreOfficeKit can't load (`smoke_test_lok`); a
  conversion regression that looks like a code bug may actually be a missing
  LOK shared library in the environment.
- The `disable_cleanup`/`disable_worker`/`local_queue` Cargo features gate
  local-dev behavior — don't assume they're enabled in deployed builds.
- Removing the job folder is the only disk cleanup; the conversion child's
  `TMPDIR` and LibreOffice profile (`UserInstallation`) point there so
  LibreOffice's scratch files and profile go with it. Anything written
  elsewhere stays on the task's 20 GiB ephemeral disk until ECS replaces the
  task. A full disk looks like LibreOffice failing
  (`loadComponentFromURL returned an empty reference`, `Failed to save
  document`) next to `No space left on device`; check
  `ecs.fargate.ephemeral_storage.utilized` before debugging LibreOffice.
- The worker converts up to `queue_max_messages` messages at once, so every
  conversion child needs its own LibreOffice profile: children initializing
  one shared profile together crash while starting (`DeploymentException`,
  "Unspecified Application Error" on stderr).
- Conversions load with `Batch=true` (`LOK_LOAD_OPTIONS`), which cancels
  every dialog LibreOffice opens in the child; without it a damaged file (a
  truncated package, or one missing `[Content_Types].xml` or `_rels/.rels`)
  waits on "repair this file?" until the conversion times out. Such a file
  now fails at once with `loadComponentFromURL returned an empty reference`,
  the same message a full disk gives.
- A conversion's steps are logged from the child (`lok initialized`,
  `document loaded`, `document saved`, with durations); a timeout logs
  `wait_sites`, the child's threads with their kernel wait channels and the
  system calls they are blocked in, read from `/proc` just before it is
  killed, so a hang shows which step it stopped in and what it waits on.
- Any `tracing::error!` inside `process_message` errors its span and counts
  toward the internal span error monitor; log expected outcomes (such as a
  job folder that is already gone) below `error`, and let the returned error
  mark real failures.
- The convert queue's visibility timeout (`infra/stacks/convert-service`)
  must stay above `conversion_timeout`; failed messages go to the DLQ after
  their second receive.
- `/health` runs on the same tokio runtime as the worker, and the target
  group replaces a task after two 5 s health-check timeouts 10 s apart, with
  no grace period. Never block a runtime thread for the length of a
  conversion: a blocking wait let four slow or hung conversions hold all of a
  4 vCPU task's runtime threads, and production replaced tasks that were
  nearly idle. Waits go through `spawn_blocking`.
- A failed attempt keeps its message for the visibility timeout, which holds
  the queue's oldest-message age near ten minutes even with nothing waiting:
  judge the backlog by visible messages, as the stack's scaling policy does
  (visible messages per desired task).
- DOCX conversions report `Completed`/`Failed` to the job update Lambda
  (`WEB_SOCKET_RESPONSE_LAMBDA`) only when the message's `notify_job` is set
  (`job_update` in `src/process/convert.rs`). The Lambda fails on job ids it
  doesn't track, and async invocation retries each failure twice, so a
  producer that mints its own `job_id` must send `notify_job: false`.
- The paged docx backfill orders by `"updatedAt"` and pages by offset, so its
  pages shift as documents are edited: never aim `limit`/`offset` at
  particular documents, which converts other people's files too. Name them with
  `document_ids`.

## Related

- Rules: `.agents/rules/config-and-service-urls.md`
