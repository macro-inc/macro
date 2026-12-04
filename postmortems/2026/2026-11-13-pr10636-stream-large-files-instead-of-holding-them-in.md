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
source: backfilled
---

# fix(file-upload): stream large files instead of holding them in memory

[#10636](https://github.com/macro-inc/macro/pull/10636), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

Uploading a single file read the whole file into an `ArrayBuffer`, hashed it, and sent that buffer as the PUT body. Measured in Chromium, the rise over the tab's baseline while one file uploaded:

| File | Renderer before | Browser process before | Renderer after | Browser process after |
|---|---|---|---|---|
| 1.9 GB | +2,738 MB | +1,877 MB | +131 MB | +4 MB |
| 1 GB | +1,932 MB | +1,000 MB | +22 MB | +4 MB |
| 300 MB | +472 MB | +299 MB | +60 MB | +4 MB |

A browser that limits tab memory can kill and reload the page in the middle of a large upload, and the upload is lost.

## Fix

```
before: File ──arrayBuffer()──► whole file in memory ──► WebCrypto SHA-256
                                        └──────────────► PUT body

after:  File ≤ 32 MB ──► arrayBuffer() ──► WebCrypto SHA-256 (as before)
        File > 32 MB ──► hash worker: slice 8 MB ► noble sha256.update ► progress
                                                                   └──► Preparing N%
        File ─────────────────────────────────────────────────────────► PUT body
```

The `File` is the PUT body, so the browser streams it from disk while sending. The hash still has to come first, because the presigned URL carries the SHA-256. WebCrypto has no incremental digest, so a large file is hashed with `@noble/hashes` in 8 MB chunks inside a worker, which keeps the page responsive and holds at most one chunk.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/util/hashFile.test.ts`
- `apps/web/src/lib/service-clients/service-storage/util/upload-native.test.ts`

## Prior art

_not recorded_
