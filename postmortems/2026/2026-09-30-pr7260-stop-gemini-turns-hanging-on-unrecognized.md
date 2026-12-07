---
pr: 7260
title: "fix(agent): stop Gemini turns hanging on unrecognized thinking config"
date: 2026-09-30
area: "agent"
crates:
  - "agent"
paths:
  - "crates/agent/src/model/gemini.rs"
  - "crates/agent/src/model/gemini/test.rs"
severity: user-facing
source: enriched
---

# fix(agent): stop Gemini turns hanging on unrecognized thinking config

[#7260](https://github.com/macro-inc/macro/pull/7260), merged 2026-09-30.

## Symptom

A Gemini turn could stay silent until the idle timeout.

## Root cause

`thinking_params` emitted snake-case keys that Rig did not deserialize as generation configuration. The request lost both streamed thought summaries and its output cap.

## Fix

`gemini.rs` emits the camel-case keys accepted by `AdditionalParameters`. Rig can forward the thought setting and copy the output limit.

## How it was found

_not recorded_

## Prevention

`thinking_params_ask_for_thought_summaries` in `crates/agent/src/model/gemini/test.rs` checks deserialization through Rig and rejects unexpected leftover keys.

## Prior art

None found.
