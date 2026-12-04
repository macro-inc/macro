---
pr: 10747
title: "fix(search): keep one matching mode for every page of a search"
date: 2026-11-13
area: "search"
crates:
  - "models_search_cursor"
  - "search_service"
paths:
  - "crates/models_search_cursor/src/lib.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "crates/search_service/src/api/search/terms.rs"
  - "crates/search_service/src/api/search/terms/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): keep one matching mode for every page of a search

[#10747](https://github.com/macro-inc/macro/pull/10747), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

With dynamic term matching on, each storage-service process learns a caller's flag in the background: the caller's first qualifying search in a process runs strict, and later ones run dynamic. Pages of one search can be served by different processes, so a later page could run strict after dynamic ones. On dev, one walk through a 12-result dynamic query ended at 7 results when a page was served strict by a process that had not read the flag yet.

## Fix

```
page 1   no cursor            -> mode decided from the request and the flag
                              -> next cursor carries document_term_matching: all | dynamic
page 2+  cursor with a mode   -> that mode, no flag read
         cursor without one   -> decided per page, as before
```

The mode is only read from a cursor when the request itself asks for dynamic matching and has three or more terms, so a cursor changes nothing for a caller that did not ask (the SDK and AI tools never do). For a request that does ask, the cursor decides: the flag switches first pages, and a search already under way keeps its mode after the flag changes.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
