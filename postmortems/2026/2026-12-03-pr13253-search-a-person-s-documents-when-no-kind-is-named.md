---
pr: 13253
title: "fix(universal-input): search a person's documents when no kind is named"
date: 2026-12-03
area: "universal-input"
crates:
  - "universal_input"
paths:
  - "crates/universal_input/eval/README.md"
  - "crates/universal_input/eval/baseline.json"
  - "crates/universal_input/prompts/README.md"
  - "crates/universal_input/prompts/typed_search_scope_prompt.txt"
  - "crates/universal_input/src/domain/search.rs"
  - "crates/universal_input/src/domain/search/test.rs"
  - "crates/universal_input/src/outbound/test.rs"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(universal-input): search a person's documents when no kind is named

[#13253](https://github.com/macro-inc/macro/pull/13253), merged 2026-12-03.

## Symptom

A search draft asking what someone wrote or sent without naming a type could search for the whole sentence and return nothing.

## Root cause

The first-stage type prompt returned all types for the implied category. That mode did not expose a document author filter.

## Fix

Teach `typed_search_scope_prompt.txt` to select Documents for implied document requests and recognize the corresponding aliases in `universal_input/src/domain/search.rs`. This lets the extractor use the person as an author and retain the remaining keywords.

## How it was found

_not recorded_

## Prevention

`universal_input/eval/baseline.json` adds two cases, with coverage in `src/domain/search/test.rs` and `src/outbound/test.rs`.

## Prior art

- [#13168](https://github.com/macro-inc/macro/pull/13168): Recognized explicit documents-written-by queries.
