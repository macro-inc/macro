---
pr: 926
title: "fix(dcs): fix non-sync-service `md` attachments"
date: 2026-01-12
area: "dcs"
crates: []
paths:
  - "js/lexical-service/bun.lock"
  - "js/lexical-service/src/endpoints/cognition-presigned.ts"
  - "js/lexical-service/src/index.ts"
  - "rust/cloud-storage/lexical_client/src/parse_markdown.rs"
  - "rust/cloud-storage/scribe/src/document/fetcher.rs"
severity: user-facing
source: backfilled
---

# fix(dcs): fix non-sync-service `md` attachments

[#926](https://github.com/macro-inc/macro/pull/926), merged 2026-01-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Add `presignedUrl` endpoint to lexical service
- Route `presignedUrl` markdown attachments to new lexical endpoint

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
