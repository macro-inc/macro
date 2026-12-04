---
pr: 13224
title: "fix(agent): keep earlier requests' SDK docs byte-identical across turns"
date: 2026-12-02
area: "agent"
crates:
  - "agent_code_mode"
  - "agent_inmem"
paths:
  - "crates/agent_code_mode/src/domain/documentation.rs"
  - "crates/agent_code_mode/src/domain/documentation/test.rs"
  - "crates/agent_inmem/AGENTS.md"
  - "crates/agent_inmem/src/domain/turn_docs.rs"
  - "crates/agent_inmem/src/domain/turn_docs/test.rs"
  - "crates/agent_inmem/src/outbound/rig_engine/measure_prompt_cache.rs"
  - "crates/agent_inmem/src/rig_engine.rs"
severity: user-facing
source: backfilled
---

# fix(agent): keep earlier requests' SDK docs byte-identical across turns

[#13224](https://github.com/macro-inc/macro/pull/13224), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Agent sessions re-wrote their whole cached context between turns that were well inside the provider's cache lifetime. The main cause was `SessionDocs` in `agent_inmem`. Each turn's SDK documentation is appended to the user message that asked for it. Once a session held more than 64 KiB of it, `SessionDocs` cleared the documentation from **every earlier user message**. That changed the request ahead of the whole history, so the cache read back only the tools and the shared system block, and everything after them was written to the cache again.

A code-mode turn picks 20–60 KiB, so a busy session hit the budget every one or two turns, not "every few turns" as the comment expected. In a sampled session, 6 of the 10 large rewrites (265k–420k tokens each) happened on the turn where the budget cleared. The drop fired 26–72 times a day across sessions. The estimated saving is about $10–14/day in Anthropic cache writes.

This applies to **every provider**. The docs are injected in `rig_engine` before any provider request is built, so Anthropic, OpenAI and Gemini all lost their cached prefix on the same turns.

## Fix

```
before (turn N+1 after the budget fills)        after
user 1 + <macro_sdk>A</macro_sdk>  -> user 1    user 1 + <macro_sdk>catalog, A</macro_sdk>   (unchanged forever)
user 2 + <macro_sdk>B</macro_sdk>  -> user 2    user 2 + <macro_sdk>B</macro_sdk>            (unchanged forever)
user 3 + <macro_sdk>C</macro_sdk>               user 3 + <macro_sdk>C</macro_sdk>            (only what no earlier request holds)
        ^ prefix changes at user 1                      ^ prefix only grows
```

Documentation attached to a request is fixed once sent. A new request carries only the catalog and entity sections that no earlier request holds, which bounds growth without editing history. A summary that replaces earlier requests forgets their documentation, so a later request that needs it receives it again.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
