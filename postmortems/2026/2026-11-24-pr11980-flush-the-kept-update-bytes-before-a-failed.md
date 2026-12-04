---
pr: 11980
title: "fix(desktop): flush the kept update bytes before a failed download returns"
date: 2026-11-24
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tauri/src-tauri/src/desktop_update/desktop/download.rs"
severity: user-facing
source: backfilled
---

# fix(desktop): flush the kept update bytes before a failed download returns

[#11980](https://github.com/macro-inc/macro/pull/11980), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

`Store::fetch` writes each chunk with tokio's `File::write_all`. That call hands the chunk to a blocking-pool write and returns before the bytes reach the disk. When the response failed mid-transfer, the `?` returned and dropped the file with that write still running; only the success path called `sync_all`. A caller reading `download.partial` right after the error could find it empty.

`a_failed_transfer_keeps_its_bytes_for_the_next_attempt` reads the file immediately, so it failed intermittently in `Desktop app / Test on Linux` with `left: ""` vs `right: "Macro upda"`.

## Fix

On a chunk error, flush the file before returning the error, so the bytes the transfer received are on disk when `download` returns. The test then no longer depends on how fast the blocking pool runs.

Stress check, full `app` lib tests beside 24 busy loops in a 600% CPU systemd scope:

| | runs | failures |
| --- | --- | --- |
| before | 200 | 4 (all this test, same assert) |
| after | 600 | 0 |

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
