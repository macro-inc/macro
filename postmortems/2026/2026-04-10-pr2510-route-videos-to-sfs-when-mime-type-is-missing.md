---
pr: 2510
title: "fix(upload): route videos to SFS when MIME type is missing"
date: 2026-04-10
area: "upload"
crates: []
paths:
  - "js/app/packages/core/util/upload.ts"
severity: user-facing
source: backfilled
---

# fix(upload): route videos to SFS when MIME type is missing

[#2510](https://github.com/macro-inc/macro/pull/2510), merged 2026-04-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- When dragging `.mov` files from Finder into a channel input, the browser sets an empty `file.type` MIME, causing videos to upload to DSS instead of the static file service
- Added a filename extension fallback in `chatRuleset` so image/video files always route to SFS regardless of MIME type

## How it was found

_not recorded_

## Prevention

- [x] Drag a `.mov` file from Downloads into channel input → uploads as static video
- [x] Drag a `.mp4` file from Downloads → still uploads as static video
- [x] Paste a video from clipboard → still works
- [x] `bun check` passes
- [x] Existing upload tests pass

## Prior art

_not recorded_
