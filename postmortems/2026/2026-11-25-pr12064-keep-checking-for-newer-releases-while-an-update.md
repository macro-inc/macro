---
pr: 12064
title: "fix(desktop): keep checking for newer releases while an update is ready"
date: 2026-11-25
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/src/desktop_update/desktop.rs"
  - "apps/web/tauri/src-tauri/src/desktop_update/desktop/download.rs"
  - "apps/web/tauri/src-tauri/src/desktop_update/desktop/test.rs"
  - "apps/web/tauri/src-tauri/src/desktop_update/state.rs"
  - "apps/web/tauri/src-tauri/src/desktop_update/state/test.rs"
severity: user-facing
source: backfilled
---

# fix(desktop): keep checking for newer releases while an update is ready

[#12064](https://github.com/macro-inc/macro/pull/12064), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

A desktop app user kept getting the "Desktop app update ready" notice back after each Restart. Telemetry shows the chain:

- One 2026.1117.0 process stayed open for six days. It had downloaded 2026.1118.0, and that download stayed Ready while 2026.1119.x and 2026.1123.0 shipped.
- Restart installed 1118. The relaunched 1118 found 1123 (and an OTA bundle) within seconds and prompted again.
- The result was three prompts and three restarts in about a minute.

The cause is `State::begin_check`: it refused every check while an update was Ready. An app left open never looked at the feed again, so it installed a stale release and only found the next one after relaunching. The notice's own dismissal works as designed (per `native:<version>` id, kept across launches). Each reappearance was a new update id, not a lost dismissal.

Task: https://macro.com/app/task/01a20f5f-8094-700b-9240-8e984e52fc7c

## Fix

```
Ready(1118) ──6h check──▶ feed offers 1123 (newer)
     │                         │
     │ stays Ready, installable│ downloads to native-update/next/, verified
     │                         ▼
     └──────────── under the state lock, if still ready:
                    rename next/download.bin over download.bin
                    → Ready(1123), a new notice id, so the notice shows once
```

A Restart or quit at any point installs whichever update is ready at that moment. While an update is ready, these keep it as it is:

- a failed download
- a feed that offers the same, an older or no release
- a release this Mac can't run
- an install that has already started

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
