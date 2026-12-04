---
pr: 3864
title: "fix: update search tool prompt"
date: 2026-06-09
area: "repo"
crates: []
paths:
  - "js/app/packages/service-clients/service-cognition/generated/tools/types.ts"
  - "rust/cloud-storage/ai_tools/src/prompts/base.md"
  - "rust/cloud-storage/ai_tools/src/search/search_service/content.rs"
  - "rust/cloud-storage/ai_tools/src/search/search_service/name.rs"
severity: user-facing
source: enriched
---

# fix: update search tool prompt

[#3864](https://github.com/macro-inc/macro/pull/3864), merged 2026-06-09.

## Symptom

The AI sent semantic-style requests to keyword search tools.

## Root cause

The name and content search tool descriptions did not sufficiently distinguish literal lookup from semantic search.

## Fix

`search/search_service/content.rs` and `name.rs` revise the descriptions to guide literal term lookup. `prompts/base.md` adds the product documentation as a reference.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3773](https://github.com/macro-inc/macro/pull/3773): Earlier change clarifying which tool to use for activity summaries.
