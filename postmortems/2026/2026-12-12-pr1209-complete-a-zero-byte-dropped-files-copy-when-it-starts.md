---
pr: 1209
title: "fix(desktop): complete a zero-byte dropped file's copy when it starts"
date: 2026-12-12
area: "desktop"
crates:
  - "src-tauri"
paths:
  - "apps/web/tauri/src-tauri/src/desktop/upload_files.rs"
severity: user-facing
source: written
---

# fix(desktop): complete a zero-byte dropped file's copy when it starts

[#1209](https://github.com/macro-inc/macro-internal/pull/1209).

## Symptom

In the desktop app, dropping an empty (zero-byte) file that had to be copied
into the app failed with "desktop file copy is incomplete".

## Root cause

`begin_copy` recorded every copy as pending in `copies`, and only an
`append_copy` whose chunk reached the copy's size removed it. The web side's
`copyForNativeUpload` loops `offset < file.size`, so for an empty file it sent
no chunk and the copy stayed pending; `registered_path` refuses pending copies.

## Fix

`begin_copy` still creates the empty file and registers its token, but records
no pending copy when the size is 0: the copy is complete at birth. No web
change, so OTA web bundles work against this native build.

## How it was found

Reading the copy flow added in #376: the size-0 case never reaches the
completion branch. The new unit test fails on the old code.

## Prevention

`completes_a_zero_byte_copy_without_any_chunk` in `upload_files.rs`. A
protocol whose completion is triggered by data arriving needs an explicit
case for zero data.

## Prior art

[#376](https://github.com/macro-inc/macro-internal/pull/376) introduced the
chunked copy and missed the empty-file case;
[#13142](https://github.com/macro-inc/macro/pull/13142) moved large-file
uploads from disk into Rust.
