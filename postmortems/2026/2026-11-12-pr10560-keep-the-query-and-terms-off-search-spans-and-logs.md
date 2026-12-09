---
pr: 10560
title: "fix(search): keep the query and terms off search spans and logs"
date: 2026-11-12
area: "search"
crates:
  - "crm"
  - "name_search"
  - "search_service"
paths:
  - "Cargo.lock"
  - "crates/crm/src/domain/search_service.rs"
  - "crates/crm/src/outbound/search_repo.rs"
  - "crates/name_search/Cargo.toml"
  - "crates/name_search/src/chat.rs"
  - "crates/name_search/src/chat/test.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/Cargo.toml"
  - "crates/search_service/src/api/search.rs"
  - "crates/search_service/src/api/search/caller.rs"
  - "crates/search_service/src/api/search/crm_company.rs"
  - "crates/search_service/src/api/search/document.rs"
  - "crates/search_service/src/api/search/enrich.rs"
  - "crates/search_service/src/api/search/simple/simple_chat.rs"
  - "crates/search_service/src/api/search/simple/simple_chat/test.rs"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "crates/search_service/src/api/search/span_capture.rs"
  - "crates/search_service/src/api/search/unified.rs"
  - "deny.toml"
severity: user-facing
source: enriched
---

# fix(search): keep the query and terms off search spans and logs

[#10560](https://github.com/macro-inc/macro/pull/10560), merged 2026-11-12.

## Symptom

Unified search traces and logs recorded user queries and filter values.

## Root cause

Unified search instrumentation captured the request body, nested name-search spans captured the search term, and the two handlers logged the query.

## Fix

`unified_search_span` records the effective search mode, page size, entity types, caller kind, and term counts. The handlers and name-search spans remove raw query fields.

## How it was found

_not recorded_

## Prevention

The diff updates `crates/name_search/src/chat/test.rs`, `crates/search_service/src/api/search/simple/simple_chat/test.rs`, and `crates/search_service/src/api/search/simple/simple_unified/test.rs`.

## Prior art

None found.
