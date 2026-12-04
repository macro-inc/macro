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
source: backfilled
---

# fix(agent): lift the 16K output cap and fill Word docs by duplicating them

[#9128](https://github.com/macro-inc/macro/pull/9128), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

An agent asked to produce a new Word document from an existing one, with details filled in, tried to generate the .docx from scratch inside `ExecuteCode`. The code sandbox has no docx or zip library, so the model hand-wrote a zip writer, the Office XML parts and the full document text as one code argument. Partway through that argument the model response hit the agent loop's fixed 16,000-token output cap. The tool call failed, and the turn ended without a reply.

Two problems were behind that failure:

1. The agent loop capped every model response at 16K output tokens, far below what current models allow (128K on current Claude models).
2. Nothing told the agent that the right way to make a new Word document from an existing one is to duplicate it and edit the copy with `EditWordDocument`, which keeps the original formatting and needs no code.

## Fix

- `crates/agent`: `AgentLoop`'s output limit is now optional and unset by default (`with_max_tokens` still sets one).
  - The router resolves an unset limit per provider. Anthropic models ask for their model's cap, because the API requires `max_tokens` and rejects anything above the cap: 128K on current models, 64K on Haiku 4.5, Opus 4.5 and Sonnet 4.0/4.5, and 32K on Opus 4.0/4.1 (`AnthropicModel::max_output_tokens`).
  - The OpenAI Responses and Gemini APIs are sent no limit, so they allow the model's maximum.
  - OpenAI-compatible Chat Completions hosts keep 16K. Their defaults when no limit is sent, and their caps, vary per host.
  - Metered calls (`ProviderSupport::constrain`) now add the verified output ceiling to a Responses request that has no limit, as they already did for Gemini. Without this, a metered Responses call would be rejected once its limit was left unset.
- `crates/prompt`: the Word guidance now says to `DuplicateItem` a source document and edit the copy with `EditWordDocument`, matching the PowerPoint guidance's `saveAs`, and never to build a .docx in code. Duplicating a document also copies its live editing state, so edits made in Macro carry over.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
