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
source: backfilled
---

# fix(upload): make file extension matching case-insensitive

[#2525](https://github.com/macro-inc/macro/pull/2525), merged 2026-04-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- The `ReversedSuffixTrie` used for file type detection performed case-sensitive character lookups, so filenames with capitalized extensions (e.g., `.PDF`, `.DOCX`) failed to match and were not recognized as valid file types
- Added `.to_ascii_lowercase()` to the trie traversal in `string_has_suffix()` and `longest_suffix()` so extensions match regardless of case
- Added test cases for capitalized and mixed-case extensions

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/model/src/document/file_type/tests.rs`

## Prior art

_not recorded_
