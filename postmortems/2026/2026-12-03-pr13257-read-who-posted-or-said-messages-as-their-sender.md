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
source: enriched
---

# fix(universal-input): read who posted or said messages as their sender

[#13257](https://github.com/macro-inc/macro/pull/13257), merged 2026-12-03.

## Symptom

A described message search could return everyone's matches instead of filtering to the named person who posted or said them.

## Root cause

The sender extraction prompts recognized explicit From phrasing more reliably than verbs describing authorship.

## Fix

Update `typed_search_from_prompt.txt` to treat those verbs as sender cues. Update `extract_search_query_prompt.txt` to keep that sender wording out of channel keywords.

## How it was found

Repeated model runs reproduced missing sender extraction on described message searches.

## Prevention

No new regression test added.

## Prior art

- [#12760](https://github.com/macro-inc/macro/pull/12760): added author extraction for the analogous described document search.
