---
pr: 806
title: "fix: remove collapse on name/name_content search"
date: 2026-01-06
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/opensearch_client/src/search/builder.rs"
severity: user-facing
source: enriched
---

# fix: remove collapse on name/name_content search

[#806](https://github.com/macro-inc/macro/pull/806), merged 2026-01-06.

## Symptom

Name and combined name/content searches used result collapsing even when it was disabled.

## Root cause

In `opensearch_client/src/search/builder.rs`, the collapse predicate was true for `SearchOn::Name` and `SearchOn::NameContent` regardless of `self.collapse`.

## Fix

The builder now uses only `self.collapse` when deciding whether to emit a collapse clause. Name-based searches follow the same explicit setting as other search modes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
