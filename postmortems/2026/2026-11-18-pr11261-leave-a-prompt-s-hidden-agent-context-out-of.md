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
source: backfilled
---

# fix(search): leave a prompt's hidden agent context out of session search

[#11261](https://github.com/macro-inc/macro/pull/11261), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Every prompt the harness delivers starts with an `<m-agent-context>` block it composes: the current time, the agent's identity, who is asking (by email), and a thread's private context. The transcript hides that block (`stripAgentContext`), but agent-session search indexed it with every prompt, so nearly every session matched a search for its owner or its agent, on text nobody sees. `FoldedMessage::searchable_text` now drops exactly the block the transcript hides, with the same rules as `stripAgentContext`: at the start of a user's text part, a version 1 payload with nothing else, and the blank line after it. `ReadAgentSession` (`readable_text`) keeps it. Already-indexed prompts lose it on their session's next reconcile, or with `POST /internal/backfill/agent-sessions`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
