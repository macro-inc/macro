---
pr: 13133
title: "fix(agent): restore a Gemini response's signature after Rig rolls it back"
date: 2026-12-02
area: "agent"
crates:
  - "agent"
paths:
  - "crates/agent/AGENTS.md"
  - "crates/agent/src/model/gemini_replay.rs"
  - "crates/agent/src/model/gemini_replay/test.rs"
  - "crates/agent/src/model/metering_http/test/gemini_usage.rs"
severity: user-facing
source: backfilled
---

# fix(agent): restore a Gemini response's signature after Rig rolls it back

[#13133](https://github.com/macro-inc/macro/pull/13133), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Gemini 4 Hydrogen turns die mid-turn with a 400 because a tool call goes back without its thought signature.

## Fix

When Rig rolls a response back to a call the turn can't run (an unknown or unloaded tool) and asks again, it sends the response cut after that call, which never matched the recorded response, so the call went unsigned. Replay now also records, in memory for the current turn only, the digest of each response cut after each of its calls, and restores a message that matches a cut; this replaces the earlier validator-skip fallback.

## How it was found

_not recorded_

## Prevention

Added `a_response_rolled_back_at_an_unknown_tool_keeps_its_signature`, which runs the agent loop against that Hydrogen stream shape with the unknown call first and second; it fails before the change (the retry's call has no signature). Unit tests cover restoring a cut within the turn and never persisting one. `cargo nextest run -p agent` (297 passed), clippy `-D warnings` and `just check` pass.

## Prior art

_not recorded_
