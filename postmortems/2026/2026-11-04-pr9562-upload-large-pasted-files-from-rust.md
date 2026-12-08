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
source: enriched
---

# fix(desktop): upload large pasted files from Rust

[#9562](https://github.com/macro-inc/macro/pull/9562), merged 2026-11-04.

## Symptom

Pasting a large video into the desktop app could crash it.

## Root cause

The Tauri HTTP upload path copied the full body into renderer memory.

## Fix

`apps/web/tauri/src-tauri/src/desktop/pasteboard.rs` stages large macOS pasteboard files
in Rust. The Lexical file paste plugin tags the browser file with the staged handle so
native upload can stream the staged copy while the original file still supplies the
preview.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/plugins/file-paste/desktopPasteboardFiles.test.ts`
covers the desktop paste staging path.

## Prior art

None found.
