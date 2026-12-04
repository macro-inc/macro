---
pr: 3826
title: "fix: call recording preview handler"
date: 2026-06-08
area: "repo"
crates: []
paths:
  - ".github/actions/deploy-cloud-storage-pulumi/action.yml"
  - ".github/scripts/build-cloud-storage-lambdas.sh"
  - ".github/workflows/deploy-cloud-storage-on-push.yml"
  - "infra/packages/lambda/src/lambda.ts"
  - "infra/stacks/call-recording/call-recording-preview-lambda.ts"
  - "infra/stacks/call-recording/index.ts"
  - "rust/cloud-storage/README.md"
  - "rust/cloud-storage/call_recording_preview_handler/scripts/package-ffmpeg.sh"
  - "rust/cloud-storage/call_recording_preview_handler/src/event.rs"
severity: user-facing
source: enriched
---

# fix: call recording preview handler

[#3826](https://github.com/macro-inc/macro/pull/3826), merged 2026-06-08.

## Symptom

The cloud storage deploy artifact omitted the call-recording preview Lambda's FFmpeg layer.

## Root cause

`.github/scripts/build-cloud-storage-lambdas.sh` copied only `bootstrap.zip` from each Lambda output directory.

## Fix

Copy the full Lambda output directory and require `ffmpeg-layer.zip` for the preview handler in the build script and deployment workflow. Wire the layer artifact into the handler in `call-recording-preview-lambda.ts`.

## How it was found

_not recorded_

## Prevention

The build script and `.github/workflows/deploy-cloud-storage-on-push.yml` check that the preview handler includes `ffmpeg-layer.zip`.

## Prior art

None found.
