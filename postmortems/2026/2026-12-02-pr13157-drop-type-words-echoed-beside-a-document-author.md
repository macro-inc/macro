---
pr: 13157
title: "fix(universal-input): drop type words echoed beside a document author"
date: 2026-12-02
area: "universal-input"
crates:
  - "universal_input"
paths:
  - "crates/universal_input/prompts/README.md"
  - "crates/universal_input/src/domain/search.rs"
  - "crates/universal_input/src/domain/search/test.rs"
  - "crates/universal_input/src/outbound/test.rs"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(universal-input): drop type words echoed beside a document author

[#13157](https://github.com/macro-inc/macro/pull/13157), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The fallback extraction model answers a draft like "search for documents from Person B" with the query "documents" beside the author, so the search looked for that word among the author's documents and found few of them. Document, documents, doc, docs, file and files now count as echo words alongside the author's names and from/by, still all or nothing, so "budget documents" is searched as written. The live author test gains two such drafts; it failed 10 of 10 runs before this change, on the fallback's "documents", and passes 10 of 10 after.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
