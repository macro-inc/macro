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
source: enriched
---

# fix(search): read a described search's document author, "assigned to me" and keyword runs in Cmd+K

[#12760](https://github.com/macro-inc/macro/pull/12760), merged 2026-12-01.

## Symptom

Described searches could retain filler in document queries, drop assigned-to-me from task queries, or classify bare keywords as a note.

## Root cause

Document extraction only returned a query, with no author field. Prompt guidance also failed to separate the topic and filters from conversational wording.

## Fix

Add `DocumentSearchSuggestions` with an author list and emit the document owner through the `author` operator. Update relevant task and input classification guidance.

## How it was found

_not recorded_

## Prevention

Update universal input Rust and web extraction tests, plus the evaluation baseline and generalization cases.

## Prior art

None found.
