---
pr: 9562
title: "fix(desktop): upload large pasted files from Rust"
date: 2026-11-04
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/native-commands.json"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/file-paste/desktopPasteboardFiles.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/file-paste/desktopPasteboardFiles.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/file-paste/filePastePlugin.ts"
  - "apps/web/src/lib/core/mobile/nativeStagedUpload.ts"
  - "apps/web/src/lib/queries/email/local-drafts.ts"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/src/desktop.rs"
  - "apps/web/tauri/src-tauri/src/desktop/pasteboard.rs"
  - "apps/web/tauri/src-tauri/src/lib.rs"
severity: user-facing
source: backfilled
---

# fix(desktop): upload large pasted files from Rust

[#9562](https://github.com/macro-inc/macro/pull/9562), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Pasting a large video into the desktop app crashed it. The Tauri HTTP plugin copies an upload body into the renderer, so the whole file was read into JS memory.

## Fix

```
desktop paste with a file of 16 MB or more
  Rust: clone the pasteboard's files into the staging directory and hash them
  web: tag the pasted Files with the staged token
  upload: stream the staged copy through upload_staged_file_to_presigned_url
  preview: keep using the real File
```

This follows the approach the iOS pasteboard plugin already uses.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/plugins/file-paste/desktopPasteboardFiles.test.ts`

## Prior art

_not recorded_
