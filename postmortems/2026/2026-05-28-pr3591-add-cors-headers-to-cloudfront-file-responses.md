---
pr: 3591
title: "fix(sfs): add CORS headers to CloudFront /file/* responses"
date: 2026-05-28
area: "sfs"
crates: []
paths:
  - "infra/stacks/static-file-service/distribution.ts"
severity: internal
source: backfilled
---

# fix(sfs): add CORS headers to CloudFront /file/* responses

[#3591](https://github.com/macro-inc/macro/pull/3591), merged 2026-05-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- The CloudFront response headers policy for `/file/*` only set `Cross-Origin-Resource-Policy: cross-origin` (CORP) but never set `Access-Control-Allow-Origin` (CORS)
- Normal `` loading worked fine because browsers don't enforce CORS for image elements, but `fetch()` requests (used during image drag) require `Access-Control-Allow-Origin`
- Added `corsConfig` to the CloudFront response headers policy with `Access-Control-Allow-Origin: *` — safe because `/file/*` doesn't forward cookies

## How it was found

_not recorded_

## Prevention

- [ ] Deploy to staging and verify dragging images no longer produces CORS errors in the console
- [ ] Verify normal image loading still works
- [ ] Verify `curl -H "Origin: https://macro.com" <staging-sfs-url>/file/<id>` returns `Access-Control-Allow-Origin: *`

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Prior art

_not recorded_
