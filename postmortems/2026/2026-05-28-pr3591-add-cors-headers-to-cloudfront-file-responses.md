---
pr: 3591
title: "fix(sfs): add CORS headers to CloudFront /file/* responses"
date: 2026-05-28
area: "sfs"
crates: []
paths:
  - "infra/stacks/static-file-service/distribution.ts"
severity: internal
source: enriched
---

# fix(sfs): add CORS headers to CloudFront /file/* responses

[#3591](https://github.com/macro-inc/macro/pull/3591), merged 2026-05-28.

## Symptom

Dragging a hosted image could fail when the browser fetched the file across origins, even though the image displayed normally.

## Root cause

The CloudFront file response policy set a cross-origin resource policy without permitting cross-origin fetches.

## Fix

Add a CORS configuration for file responses in `infra/stacks/static-file-service/distribution.ts`. The policy allows read methods and any origin with credentials disabled.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
