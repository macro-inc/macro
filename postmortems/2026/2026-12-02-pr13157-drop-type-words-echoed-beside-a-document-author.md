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
source: enriched
---

# fix(universal-input): drop type words echoed beside a document author

[#13157](https://github.com/macro-inc/macro/pull/13157), merged 2026-12-02.

## Symptom

Author-only document searches could return few matches because the fallback extraction added the word documents as a text query.

## Root cause

`DocumentSearchSuggestions::without_author_echo` removed author-only echoes but did not recognize generic document type words.

## Fix

Treat document, doc, and file and their plurals as echo words in `universal_input/src/domain/search.rs`. Clear the query only when all words are echoes so topical queries still work.

## How it was found

The live author test reproduced the generic term in all ten baseline runs.

## Prevention

Extend document search unit and live author cases for generic type words beside an author.

## Prior art

- [#12760](https://github.com/macro-inc/macro/pull/12760): added author extraction and the original author echo filter.
