---
pr: 2940
title: "fix archive s3 path"
date: 2026-04-29
area: "unknown"
crates: []
paths:
  - "infra/stacks/web-app/index.ts"
severity: internal
source: enriched
---

# fix archive s3 path

[#2940](https://github.com/macro-inc/macro/pull/2940), merged 2026-04-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Change the S3 archive object key in `infra/stacks/web-app/index.ts` to `app/app-archive.zip`. The object is now placed under the `app/` prefix.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
