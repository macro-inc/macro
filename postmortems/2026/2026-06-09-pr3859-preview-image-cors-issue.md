---
pr: 3859
title: "fix(calls): preview image cors issue"
date: 2026-06-09
area: "calls"
crates: []
paths:
  - "js/app/packages/block-call/component/CallRecording/CallRecordingVideo.tsx"
severity: user-facing
source: enriched
---

# fix(calls): preview image cors issue

[#3859](https://github.com/macro-inc/macro/pull/3859), merged 2026-06-09.

## Symptom

The call recording player could fail to display its poster because the browser blocked the cross-origin image.

## Root cause

`CallRecordingVideo` used a presigned storage URL directly as the video poster, and that origin lacked the cross-origin resource policy the element needed.

## Fix

Fetch the poster using CORS and assign an object URL from the returned blob to the video. `CallRecordingVideo.tsx` aborts the request and revokes the object URL on cleanup.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
