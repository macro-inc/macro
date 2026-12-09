---
pr: 11278
title: "fix(search): index agent-session links and mentions as the text they show"
date: 2026-11-18
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/outbound/agent_session_search.rs"
  - "services/search_processing_service/src/outbound/agent_session_search/test.rs"
severity: user-facing
source: enriched
---

# fix(search): index agent-session links and mentions as the text they show

[#11278](https://github.com/macro-inc/macro/pull/11278), merged 2026-11-18.

## Symptom

Agent session searches matched hidden chip markup and could show it in snippets.

## Root cause

`agent_session_search.rs` put the stored message string into the search index before converting mentions and link tags to displayed text.

## Fix

The indexer uses the lenient mention parser and `PlainTextFormatter` to index what the transcript shows. Ordinary prose containing angle brackets stays readable.

## How it was found

_not recorded_

## Prevention

`services/search_processing_service/src/outbound/agent_session_search/test.rs` covers link and mention display text in the index.

## Prior art

- [#6376](https://github.com/macro-inc/macro/pull/6376): introduced indexing of agent sessions.
