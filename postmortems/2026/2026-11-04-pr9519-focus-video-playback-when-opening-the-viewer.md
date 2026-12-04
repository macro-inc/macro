---
pr: 9519
title: "fix(channels): focus video playback when opening the viewer"
date: 2026-11-04
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Media/MediaViewerDialog.tsx"
  - "apps/web/src/lib/core/component/FileDownload/browser-test/download.browser.e2e.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): focus video playback when opening the viewer

[#9519](https://github.com/macro-inc/macro/pull/9519), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Opening the expanded video viewer focused Download, so pressing Space downloaded the file instead of pausing playback.

## Fix

- Put the video first in the dialog's tab order so native playback receives the initial keyboard input.
- Cover Space pause/resume after opening and reopening, plus focus restoration on close.
- Keep the download test's cleanup independent of download-confirmation dismissal, and document the playback behavior.

[Agent session](https://macro.com/app/agent/4d59c8a2-768e-5635-bce6-e07662701719)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/FileDownload/browser-test/download.browser.e2e.ts`

## Prior art

_not recorded_
