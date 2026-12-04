---
pr: 13257
title: "fix(universal-input): read who posted or said messages as their sender"
date: 2026-12-03
area: "universal-input"
crates:
  - "universal_input"
paths:
  - "crates/universal_input/AGENTS.md"
  - "crates/universal_input/prompts/extract_search_query_prompt.txt"
  - "crates/universal_input/prompts/typed_search_from_prompt.txt"
  - "crates/universal_input/src/outbound/test.rs"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(universal-input): read who posted or said messages as their sender

[#13257](https://github.com/macro-inc/macro/pull/13257), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

"what Person A posted about the release" became a message search for "release" with no sender. The models read "from Person A" and "messages from Person A" as the sender, but often not someone who posted, said, messaged or wrote. So the search listed everyone's messages about the release, not Person A's.

## Fix

Clairic and the fallback model both read these two prompts:

- **`typed_search_from_prompt.txt`** now says whoever posted, said, messaged or wrote the messages is their sender, and that a negated one adds no sender and its wording stays in the query. The channel they posted in stays the channel.
- **`extract_search_query_prompt.txt`** gains one sentence, for when the selected search type is Channels: that sender wording is a filter, not keywords. Email and calls share this query prompt, so the sentence names the type.

The sender each model read, 3 runs per draft, message search type fixed:

| Drafts | Fallback, main | Fallback, this change | Clairic, main | Clairic, this change |
| --- | --- | --- | --- | --- |
| Someone posted, said or messaged (8) | 21/24 | 24/24 | 17/20 | 21/21 |
| Held-out set (6) | 14/18 | 18/18 | 6/6 | 18/18 |
| Negated sender, name in the topic, no sender (5) | 12/15 | 15/15 | 12/12 | 15/15 |
| The existing channel drafts (8) | 24/24 | 24/24 | 11/11 | 24/24 |

Clairic's counts exclude runs that timed out or that it could not extract; dev's Clairic was timing out often. On those runs the fallback answers. The held-out set was written before any answers were seen.

Scored on sender, channel and query together, Clairic is right on every answered run of every set except one negated draft. The fallback is right on 17/18 held-out, 15/15 negative and 24/24 existing runs.

Two wordings were dropped along the way:
- A null-query example in the query prompt made the fallback drop "budget" from "what did sam say about the budget", and in another form made Clairic drop it from "search messages in the sales channel about budget".
- Without the negation sentence, the fallback read "messages not posted by Person A" as Person A's messages.

## How it was found

_not recorded_

## Prevention

`message_search_reads_who_posted_said_or_messaged` checks the composition, Clairic and the fallback on six drafts written apart from the prompts' examples. They include a channel with nobody named, a name inside the topic and a negated sender, none of which may produce a sender. It fails on the previous prompts and passes after. `search_type_reads_documents_written_by_a_person` gains "what has Person A posted about the migration" as a message search.

## Prior art

_not recorded_
