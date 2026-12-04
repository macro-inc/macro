---
pr: 6410
title: "fix(agents): move PR registration rule into shared system instructions"
date: 2026-09-15
area: "agents"
crates:
  - "agent_harness"
  - "prompt"
paths:
  - "crates/agent_harness/src/outbound/agent_prompt_composer.rs"
  - "crates/prompt/src/about_macro.rs"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: backfilled
---

# fix(agents): move PR registration rule into shared system instructions

[#6410](https://github.com/macro-inc/macro/pull/6410), merged 2026-09-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Every user message sent to an agent was prefixed with a PR-registration instruction, exposing repeated boilerplate in the transcript. Return the composed user message unchanged and move the instruction into Macro's shared system-prompt section, which is also included in MCP server instructions.

The rule is harness-independent and applies when `macro_internal.set_pull_request` is available. Instruction delivery follows each host’s existing shared Macro prompt or public Macro MCP instructions; runtimes attached only to Internal MCP receive no separate reminder. This intentionally removes the per-message delivery guarantee rather than adding another harness-specific injection. Updated the channel agent guide.

Validation: `cargo test -p prompt -p agent_harness` and `just check` passed. Hexagonal boundaries are unchanged: prompt composition stays in its adapter and PR authorization remains in the session domain service.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
