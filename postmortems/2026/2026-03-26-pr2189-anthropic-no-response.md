---
pr: 2189
title: "fix: anthropic no response"
date: 2026-03-26
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/ai/src/tool/tool_loop/ai_client.rs"
  - "rust/cloud-storage/ai/src/tool/tool_loop/chained.rs"
  - "rust/cloud-storage/ai/src/tool/tool_loop/chat/agent.rs"
  - "rust/cloud-storage/ai/src/tool/tool_loop/chat/mod.rs"
  - "rust/cloud-storage/ai/src/tool/tool_loop/chat/test.rs"
  - "rust/cloud-storage/ai/src/tool/tool_loop/constant.rs"
  - "rust/cloud-storage/ai/src/tool/tool_loop/mod.rs"
severity: user-facing
source: enriched
---

# fix: anthropic no response

[#2189](https://github.com/macro-inc/macro/pull/2189), merged 2026-03-26.

## Symptom

Some chat requests returned no response.

## Root cause

_not recorded_

## Fix

`ai_client.rs` removes the `chained` constructor and the tool loop drops `chained.rs`. The new `chat/agent.rs` exposes `Chat::send_message`, which stores the request and initial message state before building the response stream.

## How it was found

_not recorded_

## Prevention

`ai/src/tool/tool_loop/chat/mod.rs` registers the added `chat/test.rs` module.

## Prior art

None found.
