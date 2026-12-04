---
pr: 12760
title: "fix(search): read a described search's document author, \"assigned to me\" and keyword runs in Cmd+K"
date: 2026-12-01
area: "search"
crates:
  - "docs"
  - "sdk"
  - "universal_input"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/core/search-operator-filters.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.ts"
  - "apps/web/src/features/universal-input/browser-test/search-extractions-fixture.ts"
  - "apps/web/src/features/universal-input/core/search.test.ts"
  - "apps/web/src/features/universal-input/core/search.ts"
  - "apps/web/src/features/universal-input/queries/extracted-search.test.ts"
  - "apps/web/src/features/universal-input/queries/extracted-search.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/documentSearchSuggestions.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/documentSearchSuggestionsQuery.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/searchSuggestionsOneOfSeven.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/openapi.json"
  - "apps/web/src/lib/service-clients/service-agent-harness/universal-input.test.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/universal-input.ts"
  - "crates/universal_input/AGENTS.md"
  - "crates/universal_input/eval/README.md"
  - "crates/universal_input/eval/baseline.json"
  - "crates/universal_input/eval/compare.py"
  - "crates/universal_input/eval/generalization.json"
  - "crates/universal_input/eval/test_compare.py"
  - "crates/universal_input/prompts/README.md"
  - "crates/universal_input/prompts/classify_note_prompt.txt"
  - "crates/universal_input/prompts/classify_search_prompt.txt"
  - "crates/universal_input/prompts/classify_task_prompt.txt"
  - "crates/universal_input/prompts/extract_search_document_query_prompt.txt"
  - "crates/universal_input/prompts/extract_search_prompt.txt"
  - "crates/universal_input/prompts/extract_search_query_prompt.txt"
  - "crates/universal_input/prompts/extract_search_unfiltered_query_prompt.txt"
  - "crates/universal_input/prompts/search_document_author_prompt.txt"
  - "crates/universal_input/prompts/search_task_assignees_prompt.txt"
  - "crates/universal_input/prompts/search_task_created_by_prompt.txt"
  - "crates/universal_input/prompts/typed_search_scope_prompt.txt"
  - "crates/universal_input/src/domain/search.rs"
  - "crates/universal_input/src/domain/search/test.rs"
  - "crates/universal_input/src/outbound/test.rs"
  - "docs/agent-guide/navigation.md"
  - "packages/sdk/generated/agent-harness/index.ts"
  - "packages/sdk/generated/agent-harness/types.gen.ts"
  - "packages/sdk/specs/agent-harness.json"
severity: user-facing
source: backfilled
---

# fix(search): read a described search's document author, "assigned to me" and keyword runs in Cmd+K

[#12760](https://github.com/macro-inc/macro/pull/12760), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- Rust: the document schema reads authors and rejects other types' filters; "doc" and "docs" select documents; the guidance coverage test covers the new field. The opt-in live test for document authors passes. The opt-in `search_query_excludes_consumed_filters` test fails on its `#team` channel expectation with main's prompts too, so that failure predates this change and is left as is; its new document and "me" cases sit after that assertion.
- Python: `compare.py` resolves `author` through the fixture people and reads first-person words as the viewer.
- Web: the extraction mapping, people resolution, first-person words and their dedupe, the decoder, and the operator text round trip for `type:doc author:` through Search's own query path. The universal input browser specs for search pass, except one that fails on main as well.

The harness OpenAPI spec and its generated clients (the web service client and `packages/sdk`) come from `gen-api` and the SDK's `sync-specs` and `generate`.

Docs: the navigation agent guide, the customer Search page's `author:` row, the crate guide, and the eval and prompt READMEs.

## Prior art

_not recorded_
