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
source: enriched
---

# fix(agents): move PR registration rule into shared system instructions

[#6410](https://github.com/macro-inc/macro/pull/6410), merged 2026-09-15.

## Symptom

Every user message in an agent transcript showed a repeated pull-request registration instruction.

## Root cause

`LexicalAgentPromptComposer` prefixed the rule to each composed user message.

## Fix

`agent_prompt_composer.rs` returns the composed context directly. `prompt/src/about_macro.rs` provides the rule in the shared system instructions, which also feed the public MCP instructions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
