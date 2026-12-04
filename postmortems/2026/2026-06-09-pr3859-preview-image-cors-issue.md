---
pr: 3859
title: "fix(calls): preview image cors issue"
date: 2026-06-09
area: "calls"
crates: []
paths:
  - "js/app/packages/block-call/component/CallRecording/CallRecordingVideo.tsx"
severity: user-facing
source: backfilled
---

# fix(calls): preview image cors issue

[#3859](https://github.com/macro-inc/macro/pull/3859), merged 2026-06-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Trying to load the preview image in the video tag was resulting in a CORPS issue since the image is served as S3 presigned url and not cloudfront. S3 doesn't support CORPS

So now we grab the image in the app (where we have bucket level cors supporting it) and loading that into the video tag

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
