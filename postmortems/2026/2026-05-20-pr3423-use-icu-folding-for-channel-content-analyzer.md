---
pr: 3423
title: "fix(search): use icu_folding for channel content analyzer"
date: 2026-05-20
area: "search"
crates: []
paths:
  - "infra/stacks/opensearch/helpers/constants.ts"
  - "infra/stacks/opensearch/helpers/scripts/create_indices.ts"
severity: internal
source: enriched
---

# fix(search): use icu_folding for channel content analyzer

[#3423](https://github.com/macro-inc/macro/pull/3423), merged 2026-05-20.

## Symptom

Searching channel messages with a straight apostrophe missed contractions stored with a curly apostrophe.

## Root cause

The standard analyzer in `create_indices.ts` kept the original apostrophe codepoint inside the token, so the two spellings produced different terms.

## Fix

The channel content field uses a custom analyzer with the standard tokenizer and `icu_folding` at index and query time. `constants.ts` selects the new version of the channel index.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
