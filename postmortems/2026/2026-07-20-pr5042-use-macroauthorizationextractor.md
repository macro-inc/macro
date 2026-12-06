---
pr: 5042
title: "fix(search): use MacroAuthorizationExtractor"
date: 2026-07-20
area: "search"
crates:
  - "document_storage_service"
  - "search_service"
paths:
  - "Cargo.lock"
  - "crates/search_service/Cargo.toml"
  - "crates/search_service/src/api/context.rs"
  - "crates/search_service/src/api/search/channel.rs"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/unified.rs"
  - "services/document_storage_service/src/api/context.rs"
severity: user-facing
source: enriched
---

# fix(search): use MacroAuthorizationExtractor

[#5042](https://github.com/macro-inc/macro/pull/5042), merged 2026-07-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Use `MacroAuthorizationExtractor` in the channel, simple unified, and unified search handlers. Build the shared authorization state in the search service context and use the user identity from the extractor.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
