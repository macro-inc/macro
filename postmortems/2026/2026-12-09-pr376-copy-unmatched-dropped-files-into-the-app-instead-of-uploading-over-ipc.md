---
pr: 376
title: "fix(desktop): copy unmatched dropped files into the app instead of uploading over IPC"
date: 2026-12-09
area: "desktop"
crates:
  - "web"
  - "src-tauri"
paths:
  - "apps/web/native-commands.json"
  - "apps/web/src/lib/core/mobile/nativeStagedUpload.ts"
  - "apps/web/src/lib/core/mobile/nativeStagedUpload.test.ts"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/src/desktop/upload_files.rs"
  - "apps/web/tauri/src-tauri/src/lib.rs"
severity: user-facing
source: written
---

# fix(desktop): copy unmatched dropped files into the app instead of uploading over IPC

[#376](https://github.com/macro-inc/macro-internal/pull/376).

## Symptom

Dropping a .mov screen recording into the channel composer crashed the macOS
desktop app; the same drop worked on the web.

## Root cause

A dropped file of 16 MiB or more uploads from disk only when
`stage_desktop_upload_file` matches it to a path the CEF runtime reported in a
`DragDrop` event. The CEF fork's drag bridge script keeps an `entered` flag that
any in-page drag sets and only a drop or an edge `dragleave` clears, so after an
in-page drag the next file drop reports no paths. The unmatched file then went
through the Tauri HTTP plugin, which sends the body as a JSON number array: a
16-64 MiB video exhausts memory and crashes the app.

## Fix

An unmatched large desktop `File` is copied into the app cache in 8 MiB
raw-binary IPC chunks (`begin_desktop_upload_copy`,
`append_desktop_upload_copy`), registered under a `desktop-file-` token, and
uploaded from disk by Rust like a matched drop.

## How it was found

User report; code reading of the drop, staging and upload path, and of the CEF
fork's drag bridge. Crash telemetry was not reachable.

## Prevention

Rust tests for the copy registry and vitest cases for the copy fallback. The
drag bridge reset in the CEF fork is a follow-up.

## Prior art

- [#13142](https://github.com/macro-inc/macro/pull/13142): moved large desktop
  uploads to Rust; unmatched drops still took the HTTP plugin path below its
  64 MiB guard.
