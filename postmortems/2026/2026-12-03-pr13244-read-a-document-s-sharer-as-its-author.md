---
pr: 13244
title: "fix(universal-input): read a document's sharer as its author"
date: 2026-12-03
area: "universal-input"
crates:
  - "universal_input"
paths:
  - "crates/universal_input/AGENTS.md"
  - "crates/universal_input/prompts/README.md"
  - "crates/universal_input/prompts/extract_search_document_query_prompt.txt"
  - "crates/universal_input/prompts/search_document_author_prompt.txt"
  - "crates/universal_input/prompts/search_document_examples.txt"
  - "crates/universal_input/src/outbound/test.rs"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(universal-input): read a document's sharer as its author

[#13244](https://github.com/macro-inc/macro/pull/13244), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Some ordinary requests for a person's documents still searched for the wrong thing:

- "files Person C shared with me about pricing" got no author from the fallback model, so the search wasn't narrowed to that person.
- Clairic kept "everything" as the query for "bring up everything Person B has written".
- Both models answered "shared with me" for "the onboarding docs shared with me", losing the topic.
- The fallback kept "last week" in "show docs written by me last week".

## Fix

Both models read the same author and document query prompts. The fallback also reads worked document searches as earlier turns.

- **Author prompt:** whoever shared or sent the documents is their author ("Person A shared with me", "Person A sent me"). The person they were shared with is the audience: "shared with me" with no sharer named still adds nobody.
- **Document query prompt:** it gains examples for these shapes, including "everything Person D wrote" -> null. It also keeps the topic beside "shared with me" when no sharer is named.
- **Fallback turns:** ten more worked turns cover a sharer or sender beside the topic, a lone noun topic before the sharer ("the invoice Person D sent me" keeps invoice), "I" and "my" as the author, and "shared with me" or "sent to me" with no sharer. Each uses a topic word that no live or measured draft uses; turns that reused one made the fallback drop that topic elsewhere.
- The author echo rule is unchanged.

Through the real pipeline (after the echo rule), 3 runs per draft against the expected author and query. First-person words count as the viewer, as the client reads them:

| Drafts | Fallback, main | Fallback, this change | Clairic, main | Clairic, this change |
| --- | --- | --- | --- | --- |
| The reported shapes (14) | 13/42 | 39/42 | 30/42 | 42/42 |
| Held-out set A (10) | 12/30 | 30/30 | 24/27 | 30/30 |
| Held-out set B (9) | 9/27 | 23/27 | 17/23 | 24/27 |
| A lone noun topic before the sharer (6) | 9/18 | 15/18 | 15/15 | 15/15 |
| The earlier document search sets (59) | 179/198 | 186/198 | 177/195 | 186/198 |
| Total | 222/315 | 293/315 | 263/302 | 297/312 |

Clairic's counts exclude runs that timed out or returned an unusable answer. Set B and the lone-noun set were written before the variant's answers on them were seen. Nine variants were measured before this one; the evidence is kept outside the repository.

**Topics the fallback now drops** (a query was expected and none came back):

- "find every roadmap file from Person C": 3/3 runs (main dropped it in 1 of 3).
- "the memo sam sent me yesterday": 3/3 runs. Main kept "memo" but found no author.

Clairic drops no topic, before or after. A dropped topic still lists that person's documents. The empty searches this change fixes listed nothing.

**The models now differ on one rule.** With no sharer named, Clairic answers the topic alone ("the onboarding docs shared with me" -> onboarding). The fallback keeps "shared with me" beside the topic, as the prompt asks. Making Clairic keep it also made it keep "shared with me" beside a named sharer, which cost 9 right answers on the reported shapes.

## How it was found

_not recorded_

## Prevention

`document_search_reads_its_author` gains the reported drafts and "the contract Person B sent me", which must keep contract. Each case lists the queries it accepts:

- "the onboarding docs shared with me" accepts the topic with or without "shared with me".
- "show me the hiring deck" accepts hiring or hiring deck; that case guards against a borrowed author.

Authors compare as the client reads them. The test failed 5 of 5 runs on the previous prompts and passes 10 of 10 after. The other two search live tests pass 3 of 3.

## Prior art

_not recorded_
