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
source: enriched
---

# fix(channels): focus video playback when opening the viewer

[#9519](https://github.com/macro-inc/macro/pull/9519), merged 2026-11-04.

## Symptom

Pressing Space just after opening the expanded video viewer downloaded the file instead
of controlling playback.

## Root cause

Dialog autofocus reached Download because that action appeared before the video in tab
order.

## Fix

`apps/web/src/features/channel/Media/MediaViewerDialog.tsx` places the video first in
the dialog's focus order. The native player receives Space immediately and focus returns
to the opener on close.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/FileDownload/browser-test/download.browser.e2e.ts`
tests pause and resume on open and reopen and focus restoration.

## Prior art

None found.
