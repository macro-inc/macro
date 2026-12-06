---
pr: 13138
title: "fix(universal-input): drop a document query that only repeats its author"
date: 2026-12-02
area: "universal-input"
crates:
  - "universal_input"
paths:
  - "crates/universal_input/AGENTS.md"
  - "crates/universal_input/prompts/README.md"
  - "crates/universal_input/prompts/search_document_author_prompt.txt"
  - "crates/universal_input/src/domain/search.rs"
  - "crates/universal_input/src/domain/search/test.rs"
  - "crates/universal_input/src/outbound/test.rs"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(universal-input): drop a document query that only repeats its author

[#13138](https://github.com/macro-inc/macro/pull/13138), merged 2026-12-02.

## Symptom

A described document search naming only its author could also search for that person's
name in the document text and return few or no results.

## Root cause

The fallback extractor preserved the author phrase as query text even when it also
supplied the author filter.

## Fix

`crates/universal_input/src/domain/search.rs` clears text when the extracted authors and
their linking words account for the entire document query. It preserves genuine topic
words and adds author examples in `prompts/search_document_author_prompt.txt`.

## How it was found

Live extraction runs reproduced the author echo on the fallback path, and prompt
variants still returned it.

## Prevention

`crates/universal_input/src/domain/search/test.rs` covers normalization.
`crates/universal_input/src/outbound/test.rs` checks the composed path and both adapters
in the opt-in author regression.

## Prior art

- [#12760](https://github.com/macro-inc/macro/pull/12760): Adds author extraction for described document searches.
