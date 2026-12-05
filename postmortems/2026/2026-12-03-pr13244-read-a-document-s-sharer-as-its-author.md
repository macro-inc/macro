---
pr: 13244
title: "fix(universal-input): read a document's sharer as its author"
date: 2026-12-03
area: "universal-input"
crates:
  - "universal_input"
paths:
  - "crates/universal_input/AGENTS.md"
  - "crates/universal_input/prompts/README.md"
  - "crates/universal_input/prompts/extract_search_document_query_prompt.txt"
  - "crates/universal_input/prompts/search_document_author_prompt.txt"
  - "crates/universal_input/prompts/search_document_examples.txt"
  - "crates/universal_input/src/outbound/test.rs"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(universal-input): read a document's sharer as its author

[#13244](https://github.com/macro-inc/macro/pull/13244), merged 2026-12-03.

## Symptom

Document searches could miss a named sharer or keep filler, audience, and time phrases while losing the actual topic.

## Root cause

The shared author and document query prompts did not consistently assign sharer wording to the author and preserve only the relevant query words.

## Fix

The prompts treat a named sender or sharer as the author and strip the associated request and time wording while retaining the topic. The fallback receives additional worked document examples.

## How it was found

_not recorded_

## Prevention

`crates/universal_input/src/outbound/test.rs` covers author extraction and retained topic wording.

## Prior art

- [#13221](https://github.com/macro-inc/macro/pull/13221): removed request words from the same document query extractor.
