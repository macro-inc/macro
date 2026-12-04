---
pr: 2525
title: "fix(upload): make file extension matching case-insensitive"
date: 2026-04-13
area: "upload"
crates: []
paths:
  - "rust/cloud-storage/model/src/document/file_type/suffix_trie.rs"
  - "rust/cloud-storage/model/src/document/file_type/tests.rs"
severity: user-facing
source: enriched
---

# fix(upload): make file extension matching case-insensitive

[#2525](https://github.com/macro-inc/macro/pull/2525), merged 2026-04-13.

## Symptom

Files with uppercase or mixed-case extensions could fail file-type detection.

## Root cause

`ReversedSuffixTrie` looked up each suffix character as written, so uppercase input did not match the lowercase entries.

## Fix

`string_has_suffix` and `longest_suffix` in `suffix_trie.rs` lowercase ASCII characters as they traverse the trie. Both suffix matching and document-name cleanup recognize capitalized extensions.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/model/src/document/file_type/tests.rs` adds capitalized and mixed-case cases for suffix matching and name cleanup.

## Prior art

None found.
