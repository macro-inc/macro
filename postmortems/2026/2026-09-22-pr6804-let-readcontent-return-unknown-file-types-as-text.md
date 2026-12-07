---
pr: 6804
title: "fix(documents): let ReadContent return unknown file types as text or a download url"
date: 2026-09-22
area: "documents"
crates:
  - "documents"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/documents/src/inbound/toolset/read_content.rs"
severity: user-facing
source: enriched
---

# fix(documents): let ReadContent return unknown file types as text or a download url

[#6804](https://github.com/macro-inc/macro/pull/6804), merged 2026-09-22.

## Symptom

The ReadContent tool rejected documents with missing or unsupported file types.

## Root cause

In `documents/src/inbound/toolset/read_content.rs`, type parsing was mandatory and returned an error before reaching the storage content path.

## Fix

Fall back to reading the stored object, returning valid UTF-8 inline up to 512 KiB. Stop buffering at the cap and return a presigned URL in the new `Content::Download` variant for binary or larger files.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
