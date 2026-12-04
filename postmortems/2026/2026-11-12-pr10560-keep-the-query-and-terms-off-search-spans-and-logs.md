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
source: backfilled
---

# fix(search): keep the query and terms off search spans and logs

[#10560](https://github.com/macro-inc/macro/pull/10560), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

The unified search span recorded the whole request, so traces carried the text people searched for along with every filter value. Sibling spans on the same path recorded the name-search term, and the two unified handlers logged the query. Search text can hold personal data, which the observability rule keeps off spans. The span also had nothing to split slow searches by: no mode, page size, entity types or caller.

## Fix

- `perform_unified_search` builds its span in `unified_search_span` and records nothing from the request body. It carries `search.search_on`, `search.match_type`, `search.page_size`, `search.entity_types`, `search.caller`, `search.caller_agent`, and the existing `search.terms` / `search.dropped_terms` counts.
- `search.entity_types` is the sorted list of types the search actually reaches (the OpenSearch indices queried after mode and filter gating, plus the chat, channel and CRM name searches that run), not the types the request was eligible for. The mode adjustments to the OpenSearch args moved out of the join so the value is known before the searches start.
- `search.caller` is the kind of credential the request arrived with (`session`, `macro_api_jwt`, `internal`, ...), which the handler already has. No new request parameter.
- The chat name search (`search_service` and `name_search`), the CRM company name search (handler, service and repository) and the document enrichment spans skip the term and record `term_len` where a size is useful, as the channel name search already did.
- The `unified_search` and `simple_unified_search` log lines no longer include the query.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
