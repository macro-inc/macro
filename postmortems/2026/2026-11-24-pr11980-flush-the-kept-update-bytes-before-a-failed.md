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
source: enriched
---

# fix(desktop): flush the kept update bytes before a failed download returns

[#11980](https://github.com/macro-inc/macro/pull/11980), merged 2026-11-24.

## Symptom

An interrupted native update download could return before its partial file contained received bytes.

## Root cause

The chunk error returned through `?` while Tokio still had a file write on its blocking pool. Only the successful transfer reached a sync.

## Fix

Handle chunk errors explicitly in `desktop_update/desktop/download.rs` and flush the file before returning the transfer error. Log a flush failure without replacing that original error.

## How it was found

The existing partial-download test failed intermittently in Linux desktop CI when it immediately read an empty file.

## Prevention

No new regression test added.

## Prior art

None found.
