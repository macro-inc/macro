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
source: enriched
---

# fix(agent): keep earlier requests' SDK docs byte-identical across turns

[#13224](https://github.com/macro-inc/macro/pull/13224), merged 2026-12-02.

## Symptom

Agent sessions could rewrite hundreds of thousands of cached prompt tokens between turns inside the provider's cache lifetime.

## Root cause

`SessionDocs` cleared documentation from earlier user messages when its budget was exceeded, changing the cached prefix before the history.

## Fix

Keep each request's rendered SDK documentation immutable and add only catalog or entity sections absent from earlier requests. Restore needed documentation after history is summarized.

## How it was found

Sampled session cache usage showed large rewrites coinciding with the documentation budget clearing.

## Prevention

`crates/agent_inmem/src/domain/turn_docs/test.rs` adds `each_turn_extends_the_previous_turns_request_byte_for_byte` and checks section deduplication.

## Prior art

- [#10439](https://github.com/macro-inc/macro/pull/10439): It changed which request carries SDK documentation.
- [#7646](https://github.com/macro-inc/macro/pull/7646): It preserved prompt bytes across tool loading and sessions.
