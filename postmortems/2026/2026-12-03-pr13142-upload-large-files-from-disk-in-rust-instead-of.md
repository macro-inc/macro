---
pr: 13142
title: "fix(desktop): upload large files from disk in Rust instead of over IPC"
date: 2026-12-03
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/native-commands.json"
  - "apps/web/src/components/app/GlobalHotkeys.tsx"
  - "apps/web/src/features/channel/Input/InputActions.tsx"
  - "apps/web/src/features/drive-view/drive-host-actions.ts"
  - "apps/web/src/features/drive-view/views/create-folder.tsx"
  - "apps/web/src/features/email-compose/primitives/draft-action-hotkeys.ts"
  - "apps/web/src/features/email-compose/views/compose-toolbar.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/features/next-soup/soup-view/FolderDropZone.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-create-button.tsx"
  - "apps/web/src/lib/core/directive/fileSelector.ts"
  - "apps/web/src/lib/core/mobile/nativeStagedUpload.test.ts"
  - "apps/web/src/lib/core/mobile/nativeStagedUpload.ts"
  - "apps/web/src/lib/core/util/desktopUploadPicker.test.ts"
  - "apps/web/src/lib/core/util/desktopUploadPicker.ts"
  - "apps/web/src/lib/core/util/filePicker.test.ts"
  - "apps/web/src/lib/core/util/filePicker.ts"
  - "apps/web/src/lib/core/util/platformFetch.test.ts"
  - "apps/web/src/lib/core/util/platformFetch.ts"
  - "apps/web/src/lib/core/util/upload.ts"
  - "apps/web/src/lib/core/util/uploadFile.test.ts"
  - "apps/web/src/lib/core/util/uploadFile.ts"
  - "apps/web/src/lib/queries/email/attachment.test.tsx"
  - "apps/web/src/lib/service-clients/service-storage/util/upload-native.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/upload.ts"
  - "apps/web/tauri/Cargo.lock"
  - "apps/web/tauri/desktop-cef/Cargo.lock"
  - "apps/web/tauri/desktop-cef/tauri.conf.json"
  - "apps/web/tauri/src-tauri/Cargo.toml"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/src/desktop.rs"
  - "apps/web/tauri/src-tauri/src/desktop/pasteboard.rs"
  - "apps/web/tauri/src-tauri/src/desktop/upload_files.rs"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tauri/src-tauri/src/staged_upload.rs"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: enriched
---

# fix(desktop): upload large files from disk in Rust instead of over IPC

[#13142](https://github.com/macro-inc/macro/pull/13142), merged 2026-12-03.

## Symptom

Uploading a large video from disk could crash the desktop app or fail outright.

## Root cause

The Tauri HTTP plugin converted the whole request body into a JavaScript number array and serialized it through IPC.

## Fix

Select and stage files in `desktop/upload_files.rs` and stream their bytes from native Rust. Route desktop upload pickers and attachment uploads through that path so the webview need not serialize the file contents.

## How it was found

A measurement of the prior upload path showed renderer memory growth far exceeding the file size.

## Prevention

`desktopUploadPicker.test.ts`, `nativeStagedUpload.test.ts`, and `service-storage/util/upload-native.test.ts` cover native picking, staging, and upload integration.

## Prior art

- [#9562](https://github.com/macro-inc/macro/pull/9562): Moved large pasted uploads to Rust.
