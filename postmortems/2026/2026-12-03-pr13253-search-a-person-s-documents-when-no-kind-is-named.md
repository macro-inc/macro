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
source: backfilled
---

# fix(universal-input): search a person's documents when no kind is named

[#13253](https://github.com/macro-inc/macro/pull/13253), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A search draft that asks for what someone wrote, shared or sent, without naming a kind of item, searched every kind of item for the words. "bring up everything Person B has written" became an all-types search for "Person B has written", and "find the contract Person B sent me" kept every word. An all-types search has no author field, so the person stayed as text and nothing matched.

## Fix

The search type is chosen first, in `typed_search_scope_prompt.txt`, which Clairic and the fallback model share. Its null rule is unchanged, with one exception. When a draft names no category but asks for what a person wrote, made, shared or sent, the model answers what they did, as the draft writes it, from a listed set: wrote, written, write, made, created, shared, sent, put together, emailed, messaged, posted or said. Any other wording stays null.

The prompt asks for the verb rather than "documents" because Clairic only answers words the draft holds. Asked for "documents", it returned other words from the draft ("everything", "contract") on every such draft.

`SearchType::from_scope` reads those exact words:
- emailed as email;
- messaged, posted or said as messages;
- the rest as documents, whose author is the person.

Whole words only: "postmortem" or "sent emails" is still refused, and the other model is tried. It also reads the string "null", which the fallback sometimes writes instead of JSON null, as all types; that answer used to fail the extraction.

**"sent me" with no category.** By the existing scope rules, the scope is a category the draft names, and "sent" names none. Documents carry whoever shared or sent them as their author. Email search has no sender filter, so sending "sent me" there would leave the person as words. So "sent me" reads as documents, and as email only when the draft says "emailed".

Type selection, 3 runs per draft. Main is scored with main's mapping, this change with the new one:

| Drafts | Fallback, main | Fallback, this change | Clairic, main | Clairic, this change |
| --- | --- | --- | --- | --- |
| What a person wrote, shared or sent (12) | 27/36 | 36/36 | 12/36 | 33/36 |
| Held-out set A (10) | 24/30 | 24/30 | 6/27 | 27/30 |
| Held-out set B (9) | 18/27 | 24/27 | 9/27 | 27/27 |
| A person but no listed verb (8) | 12/24 | 15/24 | 21/21 | 24/24 |
| The earlier type-selection sets (24) | 72/72 | 72/72 | 71/71 | 72/72 |

Clairic's counts on main exclude runs it could not extract. Set B and the no-verb set were written after the wording was first chosen. A review then found that drafts with other verbs broke under an earlier wording. That led to the listed verbs, the exact words and the no-verb set.

## How it was found

_not recorded_

## Prevention

- `what_a_person_did_names_the_type_that_can_hold_them` checks that every verb the prompt lists maps to its type. It also checks "null", case, and that collisions ("postmortem", "sentiment", "sent emails", "shared folders") are refused. It fails on the previous `from_scope`.
- `search_type_reads_documents_written_by_a_person` gains the two drafts, an "email me" draft and "anything from Person A" (all types). It checks the composition, Clairic and the fallback.
- `eval/baseline.json` gains both drafts as document searches by their author.

## Prior art

_not recorded_
