---
pr: 9128
title: "fix(agent): lift the 16K output cap and fill Word docs by duplicating them"
date: 2026-10-29
area: "agent"
crates:
  - "agent"
  - "prompt"
paths:
  - "crates/agent/src/agent_loop.rs"
  - "crates/agent/src/model/anthropic.rs"
  - "crates/agent/src/model/anthropic/test.rs"
  - "crates/agent/src/model/metering.rs"
  - "crates/agent/src/model/metering/test.rs"
  - "crates/agent/src/model/router.rs"
  - "crates/prompt/src/tool_usage.rs"
severity: user-facing
source: enriched
---

# fix(agent): lift the 16K output cap and fill Word docs by duplicating them

[#9128](https://github.com/macro-inc/macro/pull/9128), merged 2026-10-29.

## Symptom

An agent trying to fill a Word document hit an output limit inside a code tool call and ended the turn without a reply.

## Root cause

`AgentLoop` imposed 16,000 output tokens on every model response. Its guidance did not direct the agent to duplicate the document and edit the copy, so it tried to construct the complete file in code.

## Fix

`agent_loop.rs` defaults to the provider model's output ceiling and allows an explicit override. Word tool guidance directs the agent to duplicate the source and use `EditWordDocument` for the changes.

## How it was found

The failed turn showed the tool call being cut off at the output limit.

## Prevention

`crates/agent/src/model/anthropic/test.rs` and `crates/agent/src/model/metering/test.rs` cover output limit handling.

## Prior art

None found.
