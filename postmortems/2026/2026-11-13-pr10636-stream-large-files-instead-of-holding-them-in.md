---
pr: 10636
title: "fix(file-upload): stream large files instead of holding them in memory"
date: 2026-11-13
area: "file-upload"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/mobile/nativeStagedUpload.ts"
  - "apps/web/src/lib/core/util/hashFile.test.ts"
  - "apps/web/src/lib/core/util/hashFile.ts"
  - "apps/web/src/lib/queries/email/attachment.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/upload-native.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/upload.ts"
  - "apps/web/src/lib/workers/file-hash/hash-worker.ts"
severity: user-facing
source: enriched
---

# fix(file-upload): stream large files instead of holding them in memory

[#10636](https://github.com/macro-inc/macro/pull/10636), merged 2026-11-13.

## Symptom

A large file upload could exhaust browser memory and be lost if the tab reloaded.

## Root cause

The upload path read the complete file into an `ArrayBuffer` for both hashing and request upload.

## Fix

Hash large files in slices in a worker and send the original `File` as the PUT body. Retain the direct hash for small files and keep native staged uploads supported.

## How it was found

Chromium memory measurements during large uploads showed the browser and renderer allocations.

## Prevention

Cover hashing and staged uploads in `apps/web/src/lib/core/util/hashFile.test.ts` and `upload-native.test.ts`.

## Prior art

None found.
