---
pr: 4071
title: "fix(static/video): add mimetypes from filename for safari playback"
date: 2026-06-15
area: "static/video"
crates: []
paths:
  - "js/app/packages/core/util/create.ts"
  - "js/app/packages/core/util/uploadContentType.test.ts"
  - "js/app/packages/core/util/uploadContentType.ts"
  - "js/app/packages/core/util/uploadFile.ts"
  - "js/app/packages/service-clients/service-static-files/client.ts"
  - "js/bun.lock"
severity: user-facing
source: enriched
---

# fix(static/video): add mimetypes from filename for safari playback

[#4071](https://github.com/macro-inc/macro/pull/4071), merged 2026-06-15.

## Symptom

Uploaded video could fail to play in Safari when the file arrived without a specific MIME type.

## Root cause

The upload paths used the supplied MIME type directly instead of checking the filename when the value was absent or generic.

## Fix

`uploadContentType.ts` resolves a MIME type from the filename when needed. `create.ts` and `uploadFile.ts` pass it to both the upload request and the presigned PUT.

## How it was found

_not recorded_

## Prevention

`uploadContentType.test.ts` covers explicit types, extension inference, and replacing `application/octet-stream`.

## Prior art

None found.
