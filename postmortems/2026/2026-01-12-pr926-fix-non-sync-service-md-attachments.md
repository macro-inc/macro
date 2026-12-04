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
source: enriched
---

# fix(dcs): fix non-sync-service `md` attachments

[#926](https://github.com/macro-inc/macro/pull/926), merged 2026-01-12.

## Symptom

Markdown attachments stored outside the sync service could not be converted for AI use.

## Root cause

The Markdown document path in `DocumentFetcher` lacked handling for the single presigned storage location returned for these files.

## Fix

Route the single-URL location in `scribe/src/document/fetcher.rs` through the new `LexicalClient` Markdown conversion path. Add `CognitionPresignedEndpoint` to the Lexical service to convert the stored Lexical JSON or plain Markdown into cognition text.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
