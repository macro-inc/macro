---
pr: 2560
title: "fix(image preview): ensure image upload and fetch include Content Typ\u2026"
date: 2026-04-14
area: "image preview"
crates: []
paths:
  - "js/app/packages/core/component/DocumentPreview.tsx"
  - "js/app/packages/service-clients/service-storage/util/upload.ts"
severity: user-facing
source: enriched
---

# fix(image preview): ensure image upload and fetch include Content Typ…

[#2560](https://github.com/macro-inc/macro/pull/2560), merged 2026-04-14.

## Symptom

SVG cover previews could show a broken image when served without the correct MIME type.

## Root cause

`ImageCoverStrip` in `DocumentPreview.tsx` relied on the presigned response's content type when handing an SVG to the image element.

## Fix

`ImageCoverStrip` fetches SVG bytes and creates a blob URL with `image/svg+xml`. The storage `upload.ts` change also supplies the content type for uploads.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
