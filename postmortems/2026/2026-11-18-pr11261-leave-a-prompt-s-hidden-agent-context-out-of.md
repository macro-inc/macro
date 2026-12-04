---
pr: 11261
title: "fix(search): leave a prompt's hidden agent context out of session search"
date: 2026-11-18
area: "search"
crates:
  - "agent_fold"
  - "folds"
paths:
  - "crates/folds/agent_fold/AGENTS.md"
  - "crates/folds/agent_fold/src/domain/model/search.rs"
  - "crates/folds/agent_fold/src/domain/model/search/test.rs"
severity: user-facing
source: enriched
---

# fix(search): leave a prompt's hidden agent context out of session search

[#11261](https://github.com/macro-inc/macro/pull/11261), merged 2026-11-18.

## Symptom

Searching for an agent or owner could return sessions where those names never appeared in the visible transcript.

## Root cause

`FoldedMessage::searchable_text` indexed the injected agent-context prefix that the transcript strips.

## Fix

Session search drops that recognized prefix from user text using the transcript's matching rules. The agent-session read path still uses its full readable text.

## How it was found

_not recorded_

## Prevention

`crates/folds/agent_fold/src/domain/model/search/test.rs` covers excluding the hidden context from search.

## Prior art

None found.
