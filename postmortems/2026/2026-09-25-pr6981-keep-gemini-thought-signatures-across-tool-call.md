---
pr: 6981
title: "fix(agent): keep Gemini thought signatures across tool-call steps"
date: 2026-09-25
area: "agent"
crates:
  - "agent"
paths:
  - "crates/agent/src/completion.rs"
  - "crates/agent/src/model/gemini.rs"
  - "crates/agent/src/model/gemini/test.rs"
  - "crates/agent/src/model/mod.rs"
  - "crates/agent/src/model/router.rs"
  - "crates/agent/src/test/test_rig_invariants.rs"
  - "crates/agent/src/test/test_router.rs"
severity: user-facing
source: enriched
---

# fix(agent): keep Gemini thought signatures across tool-call steps

[#6981](https://github.com/macro-inc/macro/pull/6981), merged 2026-09-25.

## Symptom

A Gemini agent turn with tool calls could fail with an error saying a function call was
missing its thought signature.

## Root cause

The model router sent Google models through the OpenAI-compatible Chat Completions
serializer, which omitted the signature from follow-up tool requests.

## Fix

`crates/agent/src/model/router.rs` routes Google models through the native Gemini
client. `crates/agent/src/model/gemini.rs` and `crates/agent/src/completion.rs` use the
native completion model, whose serialization preserves tool-call signatures.

## How it was found

An in-app Gemini session failed after two CRM tool calls with a missing thought
signature error.

## Prevention

`crates/agent/src/test/test_rig_invariants.rs` checks native signature preservation and
the compatible serializer's omission. The diff also updates router tests and adds a
thinking-parameter test in `crates/agent/src/model/gemini/test.rs`.

## Prior art

None found.
