---
pr: 13221
title: "fix(universal-input): keep request words out of document search queries"
date: 2026-12-02
area: "universal-input"
crates:
  - "universal_input"
paths:
  - "crates/universal_input/AGENTS.md"
  - "crates/universal_input/prompts/README.md"
  - "crates/universal_input/prompts/search_document_examples.txt"
  - "crates/universal_input/src/outbound.rs"
  - "crates/universal_input/src/outbound/test.rs"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(universal-input): keep request words out of document search queries

[#13221](https://github.com/macro-inc/macro/pull/13221), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

When Clairic fails, the fallback model extracts document searches. It removed the author's name but kept the rest of the request as search words, so **Search for** read `type:doc author:… all the documents` or `type:doc author:… documents written by Person A last week` and found nothing. The author echo rule clears a query only when it holds nothing but the author's name, from/by and type words, so these got through.

## Fix

The document query prompt already lists the request words to drop, with examples, and the fallback model ignored it. Rewording its instructions barely moved it (26 to 31 of 54 runs on the tuning drafts). It does follow answered turns, so the adapter now sends nine worked document searches (`prompts/search_document_examples.txt`) as earlier user and assistant turns, in the same message shape as the real draft. Only document searches on the fallback get them. Clairic's requests, other search types and other intents are unchanged, and `without_author_echo` stays as the backstop.

The fallback model alone, 3 runs per draft with the document type fixed, scored against the expected author and query after the echo rule:

| Drafts | Before | After |
| --- | --- | --- |
| Tuning set (18) | 26/54 | 54/54 |
| Held-out set 1 (15) | 22/45 | 39/45 |
| Held-out set 2 (11) | 18/33 | 24/33 |
| Held-out set 3, topic words (12) | 15/36 | 34/36 |
| No author, worded like the examples (10) | 6/30 | 26/30 |

The examples use their own placeholder names, which never appear in the measured drafts or the live tests. Each held-out set was written before its answers were seen; set 3 also helped choose the last example. No run borrowed an example's author. Clairic over the same sets, through the same pipeline: 48/54, 39/45, 30/33, 36/36, with the same tuning-set misses as before.

`document_search_reads_its_author` gains the two drafts, a topic case ("find all the budget documents from Person A" keeps budget) and a draft with no author worded like an example ("show me the hiring deck"). It failed 5 of 5 runs before, each time on the fallback, and passes 10 of 10 after. The other two search live tests pass 3 of 3.

## How it was found

_not recorded_

## Prevention

`document_search_examples_are_answers_sent_only_to_document_searches` checks that every example answer has exactly the fields the model's strict schema requires, uses none of the live document cases' authors, and that only document searches get turns. Real drafts and examples share one user-turn builder, so the two cannot drift apart. The test does not compile against the previous adapter.

## Prior art

_not recorded_
