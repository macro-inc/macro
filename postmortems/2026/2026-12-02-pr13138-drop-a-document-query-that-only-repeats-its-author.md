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
source: backfilled
---

# fix(universal-input): drop a document query that only repeats its author

[#13138](https://github.com/macro-inc/macro/pull/13138), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

A described document search that names only its author, such as "search documents from" a lowercase name, could keep that name as the search words. Search then looked for the name as text among the author's documents and found next to nothing. It happens whenever the extraction falls back from Clairic (an error or timeout, about one draft in six in the live runs) to the agent model, which reliably keeps the name in `query`.

## Fix

Prompt examples could not move the fallback model's query: a `from` example in the document query prompt, a whole-object example in the search prompt, and an explicit "a person named as author never stays in query" rule each still returned the name as the query, 3 of 3 runs. So the fix is a narrow deterministic rule where both extractors' results meet (`WithSearchExtraction`): a document query is cleared only when every word left after removing the extracted authors' names is `from` or `by`. A real topic beside the author ("budget", "budget from" a name) and a query with no author ("<name> notes") are kept whole; nothing is partly trimmed. Two `from <name>` examples join the author guidance, so the fallback reads that wording as the author (it already did 9 of 10 times without them).

The opt-in live test `document_search_reads_its_author` now checks what users get (the production composition) and each adapter through `WithSearchExtraction`, since either can answer; a Clairic extraction error counts as handing over to the fallback, which is checked.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
