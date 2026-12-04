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
source: backfilled
---

# fix(desktop): upload large files from disk in Rust instead of over IPC

[#13142](https://github.com/macro-inc/macro/pull/13142), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Uploading a large video from the desktop app crashed it (MACRO-6773): about
100 MB took the app down, and larger files failed outright. On Tauri,
`platformFetch` sends every non-webview request, presigned S3 PUTs included,
through `@tauri-apps/plugin-http`. Its JavaScript turns the body into
`Array.from(new Uint8Array(await req.arrayBuffer()))` and invokes
`plugin:http|fetch` with JSON, so each byte crosses IPC as a decimal number and
the host parses the whole array back.

Measured, same code path in V8:

| Body | Before: plugin path | After: Rust stream |
| --- | --- | --- |
| 100 MB | +2,290 MB renderer RSS, a 357M-character IPC body for the host to parse (the crash) | — |
| 150 MB, 200 MB | `RangeError: Invalid array length` (upload fails) | — |
| 200 MiB | — | +10.5 MB peak RSS (22.4 MB vs 11.9 MB for a trivial test in the same binary; `/usr/bin/time -l` on `streams_a_200_mb_file_in_bounded_memory`, sent to a local server) |

iOS already avoids this: photo-library, pasteboard and share uploads are staged
on disk and streamed from Rust (`upload_staged_file_to_presigned_url`). This
gives the desktop app the same path for the files it actually uploads.

## Fix

```
pick (rfd, macOS/Windows) ─┐                      ┌─ Drive: hash_desktop_upload_file (Rust SHA-256)
drop (CEF DragDrop paths) ─┼─► desktop-file token ─┤
paste (existing staging)  ─┘   (path registry)     └─ upload_staged_file_to_presigned_url
                                                        disk ─► reqwest stream ─► S3
                                                        progress Channel ─► upload indicator
                                                        cancel_staged_upload ◄─ AbortSignal
```

For large files JS never holds the bytes. It holds either a placeholder `File`
(picked files of 16 MB or more, previewed through the asset protocol, like iOS
photo picks) or the real dropped `File`, tagged with the token so previews keep
using it. Smaller picks are read into real `File`s through the asset protocol,
so they take the browser path exactly as before (HEIC conversion, blob
previews).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/mobile/nativeStagedUpload.test.ts`
- `apps/web/src/lib/core/util/desktopUploadPicker.test.ts`
- `apps/web/src/lib/core/util/filePicker.test.ts`
- `apps/web/src/lib/core/util/platformFetch.test.ts`
- `apps/web/src/lib/core/util/uploadFile.test.ts`
- `apps/web/src/lib/queries/email/attachment.test.tsx`
- `apps/web/src/lib/service-clients/service-storage/util/upload-native.test.ts`

## Prior art

_not recorded_
