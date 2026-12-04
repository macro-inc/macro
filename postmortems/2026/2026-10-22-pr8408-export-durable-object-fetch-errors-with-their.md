---
pr: 8408
title: "fix(sync-service): export durable object fetch errors with their request"
date: 2026-10-22
area: "sync-service"
crates:
  - "sync-service"
paths:
  - "services/sync-service/src/durable_object.rs"
severity: user-facing
source: backfilled
---

# fix(sync-service): export durable object fetch errors with their request

[#8408](https://github.com/macro-inc/macro/pull/8408), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

Since 2026-10-17, MCP `ReadSpreadsheet` calls have been failing with `The spreadsheet sync service is unavailable. Please retry. (HTTP 502 Bad Gateway)`. The error comes from `documents::outbound::editing_worker_client` (`editing_worker_client.rs:71`).

The editing worker is not the problem. It turns any sync-service status outside `{400,401,403,404,409,413}` into that 502 (`services/ai-editing-worker/src/spreadsheet/runtime.ts:99`). The real failure is a **500 from sync-service-prod2 on `GET /document/:id/state`**: the Durable Object can't load persisted state for two spreadsheets.

Datadog evidence (us5, last 8 days of retained spans and logs):

- All mcp-server failures are `ReadSpreadsheet` calls on two documents:
  - `01a14c2b-…`: 406 failures, from 10-19 06:01Z, still ongoing ([example trace](https://us5.datadoghq.com/apm/trace/8df39d62fa6ff982b6f09209a19a64b1)).
  - `01a14708-…`: 159 failures, 10-17 07:15Z to 23:17Z.
- The sync-service `DurableObject::fetch error` logs show why:
  - `01a14708`: `failed to import snapshot : DecodeChecksumMismatchError`.
  - `01a14c2b`: `document snapshot not found: worker kv: no snapshot with key: [01a14c2b…/01a14c2b….snapshot]`.
- Only **about 87 of roughly 540** of those failures produced an exported sync-service log, and `do.request` never showed an error. Of the ~159 `01a14708` failures, exactly one logged the checksum error. This made the root cause hard to see.

The missing logs come from `DocumentSyncSession::fetch`, which logged the error after `worker_rs_otel::scope` returned. `scope` flushes buffered telemetry when its future completes, so a log emitted after it sits in the isolate's buffer. It is only exported if a later request on the same isolate flushes it. These DOs get one request every few minutes and are usually evicted before that happens.

## Fix

- `services/sync-service/src/durable_object.rs`: call `.context("DurableObject::fetch error")` inside the instrumented future passed to `worker_rs_otel::scope`, instead of after it. The log now:
  - flushes with its own invocation,
  - carries the request's trace and span ids,
  - marks `do.request` as an error (`worker-rs-otel` sets span status from the first ERROR event in a span).
- Response behaviour and error text are unchanged.

## How it was found

_not recorded_

## Prevention

- `cargo fmt -p sync_service --check`, and `cargo clippy -p sync_service` with `RUSTFLAGS=-Dwarnings` (the CI invocation).
- `cargo test -p sync_service`: 46 passed.
- Miniflare e2e suite in `services/sync-service` (`worker-build` plus `npx vitest run`): 22 files, 119 passed, 14 skipped.
- `just check`: OK.
- Not verified: the exported log and span in a live trace, because no local stack was available.


<div><a href="https://cursor.com/agents/bc-4c4930d0-fe1e-5803-88dd-3fc63273ac2c?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-4c4930d0-fe1e-5803-88dd-3fc63273ac2c&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
